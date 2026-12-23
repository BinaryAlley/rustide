//! Behavior tests for the repository picker and the Local Repositories submenu (specs/git/status-bar.md GITBAR-013, GITBAR-014 and GITBAR-021;
//! specs/git/git-menu.md GITMENU-001, GITMENU-002 and GITMENU-005).

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui::{Modifiers, point, px};
use rustide_commands::{AgentAccess, AgentConnectionId, AgentPermission, CommandArguments, CommandId, CommandOrigin, CommandOutcome, ParameterKind};
use rustide_git::{
    ChangeKind, ChangeSection, ChangedFile, RepositoryReading, RepositorySnapshot,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_testkit::Override;
use rustide_theme::Theme;
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, StateRegistry, StatusMessage, register_shell_states};
use serde_json::{Value, json};

use crate::{
    agent_folders::{OUTSIDE_REFUSAL, run_as_agent},
    changes_window::{ChangesWindow, forever},
    git_shell::{GitShell, changed},
    git_window::GitWindow,
};

/// The debug selector of the picker's panel.
const PICKER: &str = "git-repository-picker";

/// Why `git.close-repository-picker` refuses while the picker is closed.
const NOT_OPEN: &str = "The repository picker is not open.";

/// Returns the debug selector of the picker's row `index`.
fn row(index: usize) -> &'static str {
    forever(format!("git-repository-picker-row-{index}"))
}

/// Returns the debug selector of the part `part` of the picker's row `index`.
fn row_part(index: usize, part: &str) -> &'static str {
    forever(format!("git-repository-picker-row-{index}-{part}"))
}

/// Creates the folder `name` under `root` as the top folder of a repository: it holds a `.git` folder with a file in it (GITBASE-098).
#[expect(clippy::expect_used, reason = "the test fixtures must make their repository folders, or the test that calls this fails")]
fn repository_in(root: &Path, name: &str) -> PathBuf {
    let top = root.join(name);
    let data = top.join(".git");
    fs::create_dir_all(&data).expect("the repository folder can be made");
    fs::write(data.join("HEAD"), "ref: refs/heads/main\n").expect("the repository's HEAD can be written");
    top
}

/// Returns the repository at `top_folder` on `branch` with `files` changed.
fn snapshot_of(top_folder: &Path, branch: &str, files: Vec<ChangedFile>) -> RepositorySnapshot {
    RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(top_folder.to_owned()),
        branch: Override::Fixed(Some(branch.to_owned())),
        files: Override::Fixed(files),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Returns a file with changes that is not staged.
fn modified(path: &str) -> ChangedFile {
    changed(path, ChangeSection::Changes, ChangeKind::Modified)
}

/// Returns the shell with `Shop` open and `Boutique` in the recent solutions, each with its own repository on disk.
///
/// # Errors
///
/// Returns why the repositories or the service could not be set up.
pub(crate) fn shell_with_two_repositories(root: &Path) -> Result<(GitShell, PathBuf, PathBuf), String> {
    let shop = repository_in(root, "Shop");
    let boutique = repository_in(root, "Boutique");
    let mut shell = GitShell::new().map_err(|error| error.to_string())?;
    shell.open_solution(&boutique);
    shell.answer_next(RepositoryReading::Ready(Box::new(snapshot_of(&boutique, "main-b", vec![modified("b.txt")]))))?;
    shell.open_solution(&shop);
    shell.answer_next(RepositoryReading::Ready(Box::new(snapshot_of(&shop, "main-a", vec![modified("a.txt")]))))?;
    Ok((shell, shop, boutique))
}

/// Registers the shell's states, of which the status bar and the menus are two.
///
/// # Errors
///
/// Returns the identifier of a state that is registered already.
fn add_shell_states(shell: &GitShell) -> Result<(), String> {
    shell.context.update(|app| register_shell_states(app, &shell.solution)).map_err(str::to_owned)
}

/// Returns the state `id` of `shell`.
fn state(shell: &GitShell, id: &str) -> Value {
    shell.context.read(|app| StateRegistry::read(app, id)).unwrap_or_default()
}

/// Returns the state `git.repositories` of `shell`, after what Rustide started in the background has run.
fn repositories(shell: &GitShell) -> Value {
    shell.context.run_until_parked();
    state(shell, "git.repositories")
}

/// Returns the repositories of `state` as their name, path and whether they are active.
fn listed_repositories(state: &Value) -> Vec<(String, String, bool)> {
    let text = |entry: &Value, field: &str| entry.get(field).and_then(Value::as_str).map(str::to_owned);
    state
        .get("repositories")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|entry| {
            let is_active = entry.get("isActive") == Some(&json!(true));
            (text(entry, "name").unwrap_or_default(), text(entry, "path").unwrap_or_default(), is_active)
        })
        .collect()
}

/// Returns whether the picker of `shell` is open.
fn picker_is_open(shell: &GitShell) -> bool {
    repositories(shell).get("isPickerOpen") == Some(&json!(true))
}

/// Returns the items of the status bar of `shell`, as `shell.status-bar` lists them.
fn status_bar_items(shell: &GitShell) -> Vec<Value> {
    state(shell, "shell.status-bar").get("items").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the item `id` of the status bar of `shell`.
fn status_bar_item(shell: &GitShell, id: &str) -> Value {
    status_bar_items(shell).into_iter().find(|item| item.get("id") == Some(&json!(id))).unwrap_or_default()
}

/// Returns the failed message of `outcome`.
fn failure(outcome: &CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Failed { message } => message.clone(),
        CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => String::new(),
    }
}

/// Returns the Git menu as `shell.menus` lists it.
fn git_menu(shell: &GitShell) -> Value {
    let menus = state(shell, "shell.menus");
    menus.as_array().into_iter().flatten().find(|menu| menu.get("label") == Some(&json!("Git"))).cloned().unwrap_or_default()
}

/// Returns the rows of the Git menu.
fn git_menu_rows(shell: &GitShell) -> Vec<Value> {
    git_menu(shell).get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Covers GITBAR-013, GITBAR-014, GITBAR-021 and GITBASE-001: opening the picker lists the repository of the open solution and the one of a recent solution,
/// marks the active one, and the repository item of the status bar is implemented with the active repository's name and path.
#[test]
fn show_repository_picker_when_called_should_list_the_known_repositories_and_open_the_picker() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (mut shell, shop, boutique) = shell_with_two_repositories(root.path()).expect("the repositories are there");
    add_shell_states(&shell).expect("the shell states are new");

    // Act
    let outcome = shell.run("git.show-repository-picker", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let shown = repositories(&shell);
    assert_eq!(shown.get("isPickerOpen"), Some(&json!(true)), "{shown}");
    let expected = [("Shop".to_owned(), shop.to_string_lossy().into_owned(), true), ("Boutique".to_owned(), boutique.to_string_lossy().into_owned(), false)];
    assert_eq!(listed_repositories(&shown), expected);
    let item = status_bar_item(&shell, "git.repository");
    assert_eq!(item.get("text"), Some(&json!("Shop")), "{item}");
    assert_eq!(item.get("command"), Some(&json!("git.show-repository-picker")), "{item}");
    assert_eq!(item.get("isImplemented"), Some(&json!(true)), "{item}");
    assert_eq!(item.get("tooltip"), Some(&json!(format!("Repository: {}", shop.display()))), "{item}");
    let repository = state(&shell, "git.repository");
    assert_eq!(repository.get("status"), Some(&json!("ready")));
    assert_eq!(repository.get("name"), Some(&json!("Shop")));
    assert_eq!(repository.get("topFolder"), Some(&json!(shop.to_string_lossy())));
}

/// Covers GITBAR-013: closing the picker closes it, and closing it while it is closed is refused with a sentence.
#[test]
fn close_repository_picker_when_called_should_close_the_picker_and_refuse_once_closed() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (mut shell, _, _) = shell_with_two_repositories(root.path()).expect("the repositories are there");
    add_shell_states(&shell).expect("the shell states are new");
    let shown = shell.run("git.show-repository-picker", &[]);
    let was_open = picker_is_open(&shell);

    // Act
    let closed = shell.run("git.close-repository-picker", &[]);
    let is_open_after = picker_is_open(&shell);
    let again = shell.run("git.close-repository-picker", &[]);

    // Assert
    assert_eq!((shown, closed), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!((was_open, is_open_after), (true, false));
    assert_eq!(failure(&again), NOT_OPEN);
    assert_eq!(shell.context.read(|app| StatusMessage::text(app).to_string()), NOT_OPEN);
}

/// Covers GITBAR-010, GITBAR-013, GITBASE-010 and GITBASE-081: choosing another known repository makes the Git Changes window, the status bar and the states
/// show that repository, and closes the picker.
#[test]
fn switch_repository_when_called_with_another_known_repository_should_show_it_in_the_git_changes_window_status_bar_and_states() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (shell, shop, boutique) = shell_with_two_repositories(root.path()).expect("the repositories are there");
    let mut changes = ChangesWindow::new(shell).expect("the window opens");
    changes.show();
    let before = changes.text("/branchBox/text");
    changes.run("git.show-repository-picker", &[]);

    // Act
    let outcome = changes.run("git.switch-repository", &[("path", &boutique.to_string_lossy())]);
    let read = changes.git.shell.next_read().expect("the other repository is read");
    let folder = read.folder().to_path_buf();
    let while_reading = state(&changes.git.shell, "git.repository");
    let is_open = picker_is_open(&changes.git.shell);
    assert!(read.answer(RepositoryReading::Ready(Box::new(snapshot_of(&boutique, "main-b", vec![modified("b.txt")])))));
    changes.git.shell.context.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(before, "main-a");
    assert_eq!(folder, boutique);
    assert!(!is_open, "choosing a repository closes the picker");
    assert_eq!(while_reading.get("status"), Some(&json!("reading")));
    let repository = state(&changes.git.shell, "git.repository");
    assert_eq!(repository.get("status"), Some(&json!("ready")), "{repository}");
    assert_eq!(repository.get("name"), Some(&json!("Boutique")), "{repository}");
    assert_eq!(repository.get("topFolder"), Some(&json!(boutique.to_string_lossy())), "{repository}");
    assert_eq!(repository.get("branch"), Some(&json!("main-b")), "{repository}");
    assert_eq!(repository.get("changedFileCount"), Some(&json!(1)), "{repository}");
    let files = state(&changes.git.shell, "git.changed-files");
    let paths: Vec<&str> = files.get("files").and_then(Value::as_array).into_iter().flatten().filter_map(|file| file.get("path")?.as_str()).collect();
    assert_eq!(paths, ["b.txt"]);
    let expected = [("Shop".to_owned(), shop.to_string_lossy().into_owned(), false), ("Boutique".to_owned(), boutique.to_string_lossy().into_owned(), true)];
    assert_eq!(listed_repositories(&repositories(&changes.git.shell)), expected);
    assert_eq!(changes.text("/branchBox/text"), "main-b");
    let outline = changes.outline("changes");
    assert!(outline.iter().any(|line| line.contains("b.txt M")), "the changes show the other repository: {outline:?}");
    assert!(!outline.iter().any(|line| line.contains("a.txt")), "the changes of the first repository are gone: {outline:?}");
    let item = status_bar_item(&changes.git.shell, "git.repository");
    assert_eq!(item.get("text"), Some(&json!("Boutique")), "{item}");
    assert_eq!(item.get("tooltip"), Some(&json!(format!("Repository: {}", boutique.display()))), "{item}");
    assert_eq!(status_bar_item(&changes.git.shell, "git.branch").get("text"), Some(&json!("main-b")));
    assert_eq!(status_bar_item(&changes.git.shell, "git.changed-files").get("text"), Some(&json!("1")));
}

/// Covers GITBAR-013: choosing the solution's own repository switches back to it, where the solution's repository is shown again.
#[test]
fn switch_repository_when_called_with_the_solutions_own_repository_should_switch_back() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (mut shell, shop, boutique) = shell_with_two_repositories(root.path()).expect("the repositories are there");
    add_shell_states(&shell).expect("the shell states are new");
    shell.run("git.switch-repository", &[("path", &boutique.to_string_lossy())]);
    let away = shell.next_read().expect("the other repository is read");
    assert!(away.answer(RepositoryReading::Ready(Box::new(snapshot_of(&boutique, "main-b", vec![modified("b.txt")])))));
    shell.context.run_until_parked();

    // Act
    let outcome = shell.run("git.switch-repository", &[("path", &shop.to_string_lossy())]);
    let read = shell.next_read().expect("the solution's repository is read again");
    let folder = read.folder().to_path_buf();
    assert!(read.answer(RepositoryReading::Ready(Box::new(snapshot_of(&shop, "main-a", vec![modified("a.txt")])))));
    shell.context.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(folder, shop, "the solution's own repository is read from the solution's folder");
    let repository = state(&shell, "git.repository");
    assert_eq!(repository.get("name"), Some(&json!("Shop")), "{repository}");
    let expected = [("Shop".to_owned(), shop.to_string_lossy().into_owned(), true), ("Boutique".to_owned(), boutique.to_string_lossy().into_owned(), false)];
    assert_eq!(listed_repositories(&repositories(&shell)), expected);
    assert_eq!(status_bar_item(&shell, "git.repository").get("text"), Some(&json!("Shop")));
}

/// Covers GITBAR-013: when another solution is opened, the chosen repository is left for the new solution's repository.
#[test]
fn switch_repository_when_the_solution_changes_should_show_the_new_solutions_repository() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (mut shell, _, boutique) = shell_with_two_repositories(root.path()).expect("the repositories are there");
    add_shell_states(&shell).expect("the shell states are new");
    let third = repository_in(root.path(), "Third");
    shell.run("git.switch-repository", &[("path", &boutique.to_string_lossy())]);
    let away = shell.next_read().expect("the other repository is read");
    assert!(away.answer(RepositoryReading::Ready(Box::new(snapshot_of(&boutique, "main-b", vec![modified("b.txt")])))));
    shell.context.run_until_parked();

    // Act
    shell.open_solution(&third);
    let read = shell.next_read().expect("the new solution's repository is read");
    let folder = read.folder().to_path_buf();
    assert!(read.answer(RepositoryReading::Ready(Box::new(snapshot_of(&third, "main-c", Vec::new())))));
    shell.context.run_until_parked();

    // Assert
    assert_eq!(folder, third, "the new solution's folder is read, not the repository chosen before");
    let repository = state(&shell, "git.repository");
    assert_eq!(repository.get("name"), Some(&json!("Third")), "{repository}");
    let active: Vec<String> = listed_repositories(&repositories(&shell)).into_iter().filter(|(_, _, is_active)| *is_active).map(|(name, ..)| name).collect();
    assert_eq!(active, ["Third"]);
}

/// Covers GITBAR-013 and GITBASE-093: a relative path, an unknown repository and one that is not a repository are refused, and nothing changes.
#[test]
fn switch_repository_when_the_path_is_relative_unknown_or_unusable_should_refuse_it_and_change_nothing() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (mut shell, _, boutique) = shell_with_two_repositories(root.path()).expect("the repositories are there");
    add_shell_states(&shell).expect("the shell states are new");
    let elsewhere = repository_in(root.path(), "Elsewhere");
    let plain = root.path().join("Plain");
    fs::create_dir_all(&plain).expect("the plain folder can be made");
    fs::create_dir_all(plain.join(".git")).expect("an empty Git folder can be made");
    fs::create_dir_all(boutique.join("src")).expect("the subfolder can be made");
    shell.run("git.show-repository-picker", &[]);
    let relative = "Boutique".to_owned();
    let elsewhere_text = elsewhere.to_string_lossy().into_owned();
    let plain_text = plain.to_string_lossy().into_owned();
    let subfolder_text = boutique.join("src").to_string_lossy().into_owned();
    let cases = [
        ("relative path", relative.as_str()),
        ("repository not known to Rustide", elsewhere_text.as_str()),
        ("folder that is no repository", plain_text.as_str()),
        ("subfolder of a known repository", subfolder_text.as_str()),
    ];

    for (case, path) in cases {
        let before = (state(&shell, "git.repository"), repositories(&shell));

        // Act
        let outcome = shell.run("git.switch-repository", &[("path", path)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {case}: {outcome:?}");
        let message = failure(&outcome);
        if case == "relative path" {
            assert_eq!(message, format!("The path has to be absolute, and \"{path}\" is not."), "case: {case}");
        } else {
            assert!(message.contains("known to Rustide") && message.contains(path), "case: {case}: {message}");
        }
        assert_eq!((state(&shell, "git.repository"), repositories(&shell)), before, "case: {case}");
        assert!(shell.next_read().is_none(), "case: {case}: nothing is read");
    }
    assert!(picker_is_open(&shell), "the picker stays open after a refusal");
}

/// Covers GITBAR-013 and GITBASE-004: switching is refused while no solution is open.
#[test]
fn switch_repository_when_no_solution_is_open_should_refuse_it() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (mut shell, shop, _) = shell_with_two_repositories(root.path()).expect("the repositories are there");
    add_shell_states(&shell).expect("the shell states are new");
    shell.close_solution();

    // Act
    let outcome = shell.run("git.switch-repository", &[("path", &shop.to_string_lossy())]);

    // Assert
    assert_eq!(failure(&outcome), "No solution is open.");
    assert_eq!(state(&shell, "git.repository").get("status"), Some(&json!("no-solution")));
    assert!(shell.next_read().is_none());
}

/// Covers GITBAR-021, GITMENU-005 and GITBASE-087: the picker's and the submenu's commands are registered with their labels, shortcuts and parameters,
/// need no permission, and run for an agent, which was given the folder of the repository that it switches to (GITBASE-085).
#[test]
fn commands_when_registered_should_be_harmless_for_agents_and_switch_repository_should_work_for_one() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (shell, _, boutique) = shell_with_two_repositories(root.path()).expect("the repositories are there");
    add_shell_states(&shell).expect("the shell states are new");
    let expected = [
        ("git.show-repository-picker", "Show Repository Picker", Some("Ctrl+Alt+F4")),
        ("git.close-repository-picker", "Close Repository Picker", None),
        ("git.switch-repository", "Switch Repository", None),
        ("git.show-local-repositories", "Local Repositories...", None),
    ];

    for (id, label, shortcut) in expected {
        // Act
        let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id))).expect("the command is registered");
        let is_implemented = shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(id)));

        // Assert
        assert_eq!((command.label, command.shortcut, command.agent_access, is_implemented), (label, shortcut, AgentAccess::Harmless, true), "case: {id}");
    }
    let switch = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new("git.switch-repository"))).expect("the command is registered");
    let parameter = switch.parameters.first().expect("it takes the repository's path");
    assert_eq!((switch.parameters.len(), parameter.name, parameter.kind, parameter.is_required), (1, "path", ParameterKind::Path, true));

    // Act
    let path = boutique.to_string_lossy().into_owned();
    let connection = AgentConnectionId::new(1);
    let given = FolderPlace::new(boutique.clone()).follow();
    let outcome = shell.context.update(|app| {
        AgentFolders::give(app, connection, vec![given]);
        let switch_arguments = CommandArguments::default().with("path", &path);
        let needs = CommandDispatcher::command(app, CommandId::new("git.switch-repository"))
            .map(|command| CommandDispatcher::agent_needs(app, &command, &switch_arguments).map(|needs: Vec<&'static AgentPermission>| needs.len()));
        let ran = CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(connection)), |agent_app| {
            let show = CommandDispatcher::run(CommandId::new("git.show-repository-picker"), &CommandArguments::default(), agent_app);
            let close = CommandDispatcher::run(CommandId::new("git.close-repository-picker"), &CommandArguments::default(), agent_app);
            let show_again = CommandDispatcher::run(CommandId::new("git.show-repository-picker"), &CommandArguments::default(), agent_app);
            let switched = CommandDispatcher::run(CommandId::new("git.switch-repository"), &switch_arguments, agent_app);
            [show, close, show_again, switched]
        });
        (needs, ran)
    });
    shell.context.run_until_parked();
    let read = shell.next_read().expect("the other repository is read");

    // Assert
    assert_eq!(outcome.0, Some(Ok(0)), "the switch needs no permission");
    assert_eq!(outcome.1, [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(read.folder(), boutique.as_path());
    assert!(!picker_is_open(&shell), "the picker is closed again");
}

/// Returns the shell with the solution in the folder `Shop/App` open, whose repository has its top folder one folder above, in `Shop`. Two repositories of
/// recent solutions are known too: `Shop/App/Tools` in the solution's folder, and `Boutique` outside it. The top folders are returned in the order `Shop`,
/// `Tools`, `Boutique`.
#[expect(clippy::expect_used, reason = "the shell and its repositories must be possible to set up, or the test that asks for them fails")]
fn shell_above_with_repositories_inside_and_outside(root: &Path) -> (GitShell, [PathBuf; 3]) {
    let shop = repository_in(root, "Shop");
    let solution_folder = shop.join("App");
    let tools = repository_in(&solution_folder, "Tools");
    let boutique = repository_in(root, "Boutique");
    let mut shell = GitShell::new().expect("the service can be created");
    for (folder, top_folder) in [(&boutique, &boutique), (&tools, &tools), (&solution_folder, &shop)] {
        shell.open_solution(folder);
        shell.answer_next(RepositoryReading::Ready(Box::new(snapshot_of(top_folder, "main", Vec::new())))).expect("the repository is read");
    }
    (shell, [shop, tools, boutique])
}

/// Answers the read that a switch to the repository at `top_folder` started, and returns the top folder that is shown then, or `None` when nothing is read.
fn shown_after_switch(shell: &GitShell, top_folder: &Path) -> Option<Value> {
    shell.answer_next(RepositoryReading::Ready(Box::new(snapshot_of(top_folder, "main", Vec::new())))).ok()?;
    state(shell, "git.repository").get("topFolder").cloned()
}

/// Covers GITBASE-085, "Another repository": an agent without folders of its own switches to a known repository whose top folder lies in the solution's folder.
#[test]
fn switch_repository_when_an_agent_names_a_repository_in_its_folders_should_switch_to_it() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (shell, [_, tools, _]) = shell_above_with_repositories_inside_and_outside(root.path());

    // Act
    let outcome = run_as_agent(&shell, None, &[], "git.switch-repository", &[("path", &tools.to_string_lossy())]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shown_after_switch(&shell, &tools), Some(json!(tools.to_string_lossy())));
}

/// Covers GITBASE-085, "Another repository", and MCPOPTIONS-059: an agent is refused a known repository outside its folders with the sentence for files
/// outside. Nothing is read, the repository and its files stay as they are shown, and the picker that a person opened stays open.
#[test]
fn switch_repository_when_an_agent_names_a_repository_outside_its_folders_should_be_refused_and_change_nothing() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (mut shell, [_, _, boutique]) = shell_above_with_repositories_inside_and_outside(root.path());
    let shown = shell.run("git.show-repository-picker", &[]);
    let facts = |seen: &GitShell| ["git.repository", "git.repositories", "git.changed-files"].map(|id| state(seen, id));
    let before = facts(&shell);

    // Act
    let outcome = run_as_agent(&shell, None, &[], "git.switch-repository", &[("path", &boutique.to_string_lossy())]);

    // Assert
    assert_eq!(shown, CommandOutcome::Completed);
    assert_eq!(failure(&outcome), OUTSIDE_REFUSAL);
    assert!(shell.next_read().is_none(), "the repository outside the agent's folders was read");
    assert_eq!(facts(&shell), before);
    assert!(picker_is_open(&shell), "the picker stays open after a refusal");
}

/// Covers GITBASE-085, "Another repository", "an agent can always switch back to it": a person chose a repository outside, and an agent without folders of its
/// own switches back to the repository of the open solution, whose top folder is the solution's folder or lies above it.
#[test]
fn switch_repository_when_an_agent_names_the_solutions_own_repository_should_switch_back_wherever_its_top_folder_lies() {
    for is_above in [false, true] {
        // Arrange
        let root = tempfile::tempdir().expect("a temporary folder is made");
        let (mut shell, own, boutique) = if is_above {
            let (shell, [shop, _, boutique]) = shell_above_with_repositories_inside_and_outside(root.path());
            (shell, shop, boutique)
        } else {
            shell_with_two_repositories(root.path()).expect("the repositories are there")
        };
        shell.run("git.switch-repository", &[("path", &boutique.to_string_lossy())]);
        let away = shown_after_switch(&shell, &boutique);

        // Act
        let outcome = run_as_agent(&shell, None, &[], "git.switch-repository", &[("path", &own.to_string_lossy())]);

        // Assert
        assert_eq!(away, Some(json!(boutique.to_string_lossy())), "case: above: {is_above}");
        assert_eq!(outcome, CommandOutcome::Completed, "case: above: {is_above}");
        assert_eq!(shown_after_switch(&shell, &own), Some(json!(own.to_string_lossy())), "case: above: {is_above}");
    }
}

/// Covers GITBASE-085 and GITBAR-013: the folders are the agent's only, so a person switches to each known repository, in the solution's folder, outside it and
/// back to the solution's own above it.
#[test]
fn switch_repository_when_a_person_names_a_repository_inside_or_outside_the_solution_folder_should_switch_to_each() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (mut shell, [shop, tools, boutique]) = shell_above_with_repositories_inside_and_outside(root.path());

    for top_folder in [tools, boutique, shop] {
        // Act
        let outcome = shell.run("git.switch-repository", &[("path", &top_folder.to_string_lossy())]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {}", top_folder.display());
        assert_eq!(shown_after_switch(&shell, &top_folder), Some(json!(top_folder.to_string_lossy())), "case: {}", top_folder.display());
    }
}

/// Covers GITBAR-013: `git.show-local-repositories` opens the repository picker.
#[test]
fn show_local_repositories_when_called_should_open_the_repository_picker() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (mut shell, _, _) = shell_with_two_repositories(root.path()).expect("the repositories are there");
    add_shell_states(&shell).expect("the shell states are new");

    // Act
    let outcome = shell.run("git.show-local-repositories", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(picker_is_open(&shell));
}

/// Covers GITBAR-013 and GITBAR-021: a click on the repository item opens the picker above the status bar at the window's right edge, with the repositories,
/// their paths, the current mark and a check mark on the active one, and a click on another row switches to it.
#[test]
fn render_when_the_repository_item_is_clicked_should_open_the_picker_above_the_bar_at_the_right_edge_and_choose_a_repository() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (shell, shop, boutique) = shell_with_two_repositories(root.path()).expect("the repositories are there");
    let mut git = GitWindow::new(shell).expect("the window opens");
    let metrics = Theme::dark().metrics;
    let viewport = git.window.update(|window, _| window.viewport_size());

    // Act
    let clicked = git.click("git.repository-status-bar-item");
    let is_open = git.state("git.repositories").get("isPickerOpen") == Some(&json!(true));
    let panel_bounds = git.bounds(PICKER);
    let rows = [row(0), row(1)].map(|selector| git.bounds(selector));
    let names = [row_part(0, "name"), row_part(1, "name")].map(|selector| git.bounds(selector));
    let path_bounds = git.bounds(row_part(0, "path"));
    let mark_bounds = git.bounds(row_part(0, "mark"));
    let other_mark = git.bounds(row_part(1, "mark"));
    let glyph_bounds = git.bounds(row_part(0, "glyph"));
    git.click(row(1));
    let read = git.shell.next_read().expect("the chosen repository is read");
    let folder = read.folder().to_path_buf();
    let is_open_after = git.state("git.repositories").get("isPickerOpen") == Some(&json!(true));
    assert!(read.answer(RepositoryReading::Ready(Box::new(snapshot_of(&boutique, "main-b", vec![modified("b.txt")])))));
    git.window.run_until_parked();

    // Assert
    assert!(clicked && is_open, "the click on the repository item opens the picker");
    let panel = panel_bounds.expect("the picker is drawn");
    let bar_top = viewport.height - px(metrics.status_bar_height.get());
    assert_eq!(panel.size.width, px(350.0), "as wide as the branch picker from the status bar");
    assert!(panel.size.height <= px(320.0), "no taller than the branch picker from the status bar: {panel:?}");
    assert!((panel.bottom() - bar_top).abs() <= px(1.0), "its lower edge is on the bar's top: {panel:?}, bar: {bar_top:?}");
    assert!((panel.right() - viewport.width).abs() <= px(1.0), "its right edge is at the window's right edge: {panel:?}, window: {viewport:?}");
    let first = rows[0].expect("the first repository is drawn");
    let second = rows[1].expect("the second repository is drawn");
    assert_eq!(first.size.height, px(metrics.menu_row_height.get()));
    assert!(first.bottom() <= second.top() || second.bottom() <= first.top(), "each row has its place: {first:?} {second:?}");
    let first_name = names[0].expect("the first row shows its name");
    let second_name = names[1].expect("the second row shows its name");
    assert!(first.contains(&first_name.center()) && second.contains(&second_name.center()));
    let path = path_bounds.expect("the first row shows its path");
    assert!(path.left() >= first_name.right() && first.contains(&path.center()), "the path follows the name: {first_name:?}, {path:?}");
    let mark = mark_bounds.expect("the active repository is marked");
    assert!(first.contains(&mark.center()), "the mark belongs to the active row: {mark:?}, {first:?}");
    assert_eq!(other_mark, None, "the other repository is not marked");
    let glyph = glyph_bounds.expect("the rows show the repository glyph");
    assert!(first.contains(&glyph.center()) && glyph.left() <= first_name.left(), "the glyph stands before the name: {glyph:?}, {first_name:?}");
    assert_eq!(folder, boutique);
    assert!(!is_open_after, "choosing a row closes the picker");
    assert_eq!(git.bounds(PICKER), None);
    let item = status_bar_item(&git.shell, "git.repository");
    assert_eq!(item.get("text"), Some(&json!("Boutique")), "{item}");
    assert_eq!(item.get("tooltip"), Some(&json!(format!("Repository: {}", boutique.display()))), "{item}");
    assert_eq!(git.state("git.repository").get("name"), Some(&json!("Boutique")));
    let expected = [("Shop".to_owned(), shop.to_string_lossy().into_owned(), false), ("Boutique".to_owned(), boutique.to_string_lossy().into_owned(), true)];
    assert_eq!(listed_repositories(&git.state("git.repositories")), expected);
}

/// Covers GITBAR-013 and GITBAR-021: Ctrl+Alt+F4 opens the picker, and Esc or a click elsewhere closes it.
#[test]
fn render_when_the_picker_is_open_should_close_it_on_escape_and_on_a_click_outside_and_open_it_with_ctrl_alt_f4() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (shell, _, _) = shell_with_two_repositories(root.path()).expect("the repositories are there");
    let mut git = GitWindow::new(shell).expect("the window opens");
    git.window.update(|window, _| window.activate_window());
    git.window.run_until_parked();
    let viewport = git.window.update(|window, _| window.viewport_size());
    let neutral = point(viewport.width / 2.0, viewport.height / 2.0);
    git.window.simulate_click(neutral, Modifiers::none());
    git.window.run_until_parked();

    // Act
    git.window.simulate_keystrokes("ctrl-alt-f4");
    git.window.run_until_parked();
    let item = git.bounds("git.repository-status-bar-item").expect("the repository item is drawn");
    let fill = Theme::dark().colors.status_bar_item_hover_fill;
    let is_item_filled = |window: &mut GitWindow| window.boxes_painted(fill).iter().any(|filled| filled.intersects(&item));
    let opened_by_keys = git.state("git.repositories").get("isPickerOpen") == Some(&json!(true)) && git.bounds(PICKER).is_some();
    let filled_while_open = is_item_filled(&mut git);
    git.window.simulate_keystrokes("escape");
    git.window.run_until_parked();
    let is_closed_after_escape = git.state("git.repositories").get("isPickerOpen") != Some(&json!(true)) && git.bounds(PICKER).is_none();
    let filled_after_escape = is_item_filled(&mut git);
    git.shell.run("git.show-repository-picker", &[]);
    git.window.run_until_parked();
    let drawn = git.bounds(PICKER).is_some();
    git.window.simulate_click(point(px(40.0), px(40.0)), Modifiers::none());
    git.window.run_until_parked();
    let is_closed_after_click = git.state("git.repositories").get("isPickerOpen") != Some(&json!(true)) && git.bounds(PICKER).is_none();

    // Assert
    assert!(opened_by_keys, "Ctrl+Alt+F4 opens the picker");
    assert!(filled_while_open, "the repository item keeps its fill while the picker is open (GITBAR-007)");
    assert!(is_closed_after_escape, "Esc closes the picker");
    assert!(!filled_after_escape, "the fill goes when the picker closes");
    assert!(drawn, "the picker is drawn again");
    assert!(is_closed_after_click, "a click outside the picker closes it");
}

/// Covers GITMENU-001, GITMENU-002 and GITMENU-005: the Local Repositories submenu lists the known repositories as rows of `git.switch-repository`, and the
/// submenu is implemented when it has rows.
#[test]
fn menus_when_repositories_are_known_should_list_them_in_the_local_repositories_submenu() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (shell, _, _) = shell_with_two_repositories(root.path()).expect("the repositories are there");
    add_shell_states(&shell).expect("the shell states are new");

    // Act
    shell.context.run_until_parked();
    let rows = git_menu_rows(&shell);

    // Assert
    let submenu = rows.iter().find(|row| row.get("label") == Some(&json!("Local Repositories..."))).cloned().unwrap_or_default();
    let expected = json!([
        { "kind": "command", "command": "git.switch-repository", "label": "Shop", "shortcut": null, "isEnabled": true, "isImplemented": true },
        { "kind": "command", "command": "git.switch-repository", "label": "Boutique", "shortcut": null, "isEnabled": true, "isImplemented": true },
    ]);
    assert_eq!(submenu.get("kind"), Some(&json!("submenu")), "{submenu}");
    assert_eq!(submenu.get("isImplemented"), Some(&json!(true)), "{submenu}");
    assert_eq!(submenu.get("rows"), Some(&expected), "{submenu}");
}

/// Covers GITMENU-001 and GITBAR-013: a click on a row of the Local Repositories submenu switches to that repository.
#[test]
fn click_when_a_row_of_the_local_repositories_submenu_is_clicked_should_switch_to_that_repository() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let (shell, _, boutique) = shell_with_two_repositories(root.path()).expect("the repositories are there");
    let mut git = GitWindow::new(shell).expect("the window opens");
    let row_index =
        git_menu_rows(&git.shell).iter().position(|row| row.get("label") == Some(&json!("Local Repositories..."))).expect("the submenu stands in the Git menu");

    // Act
    let is_open = git.click("menu-strip-Git");
    let submenu_row = forever(format!("menu-0-row-{row_index}"));
    let pointed = git.point_at(submenu_row);
    let submenu = [git.bounds("menu-1-row-0"), git.bounds("menu-1-row-1")];
    git.click("menu-1-row-1");
    let read = git.shell.next_read().expect("the chosen repository is read");

    // Assert
    assert!(is_open && pointed, "the Git menu and its submenu open");
    assert!(submenu.iter().all(Option::is_some), "the submenu lists both repositories: {submenu:?}");
    assert_eq!(read.folder(), boutique.as_path());
    assert_eq!(git.bounds("menu-0"), None, "the menu closes after a row is chosen");
}
