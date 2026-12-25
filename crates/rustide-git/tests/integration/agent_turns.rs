//! Behavior tests for what is looked at once more when the turn of an agent's Git operation comes, and for an agent's answers while a hook lies where it could
//! change it (specs/git/shared-behavior.md, GITBASE-101 and GITBASE-102; specs/options/mcp-page.md, MCPOPTIONS-041 and MCPOPTIONS-043).

use std::{fs, io, path::Path};

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{
    ASK_BEFORE_USING_UNSAVED_FILES, ChangeKind, ChangeSection, ChangedFile, GitOperation, OperationOutcome, OperationRunner as _, RepositoryPath,
    fixtures::{RepositorySnapshotOverrides, TestRepository},
};
use rustide_testkit::Override;
use rustide_user_interface::{CommandDispatcher, DISCARD_UNSAVED_WORK, SettingsRegistry, StatusMessage, fixtures::switch_mcp};
use serde_json::{Value, json};

use crate::{
    agent_folders::{OUTSIDE_REFUSAL, described, path_in_repository, run_as_agent, window_above_the_solution},
    agent_folders_links::{is_asking, question},
    branches_questions::{open_changed, shell_with_branches},
    branches_support::{finish_all, load_branches, message_text, repository_with_two_branches, shell_with_repository},
    changes_window::{modified, snapshot_of},
    git_shell::{GitShell, changed, work_folder, work_path},
    repository_window::{RepositoryWindow, example_repository},
    untrusted_repository::make_executable,
};

/// What names the permission that an operation needs whose hooks an agent could change.
const NEEDS_RUN_PROGRAMS: &str = "needs the permission Run Programs";

/// Runs the command `id` with `arguments` as an agent without permissions, and lets nothing go on that it left for later.
fn start_as_agent(shell: &GitShell, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
    let arguments = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
    shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [].into(), run))
}

/// Returns the shell with the branches `main`, which is checked out, and `feature`, and no changed file, so that an agent may check out.
fn shell_without_changes() -> GitShell {
    let mut shell = shell_with_branches();
    shell.refresh();
    shell.answer_reads(&snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        branch: Override::Fixed(Some("main".to_owned())),
        files: Override::Fixed(Vec::new()),
        ..RepositorySnapshotOverrides::default()
    }));
    shell
}

/// Returns what the next operation that starts does, if one does.
fn next(shell: &GitShell) -> Option<String> {
    shell.next_operation().map(|started| described(started.operation()))
}

/// Returns the problem of the operation that the command which answered `outcome` started, or an empty text.
fn problem_of(shell: &GitShell, outcome: &CommandOutcome) -> String {
    let CommandOutcome::Started { operation } = outcome else { return String::new() };
    shell.operation(*operation).and_then(|state| state.get("problem")?.as_str().map(str::to_owned)).unwrap_or_default()
}

/// Gives the open question of `shell` the answer `answer` as an agent for whom the permissions called `names_on` are on.
fn answer_as_agent(shell: &GitShell, names_on: &[&'static str], answer: &str) -> CommandOutcome {
    let number = question(shell).get("id").map_or_default(Value::to_string);
    run_as_agent(shell, None, names_on, "window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Has `repository` name a folder of its work tree for the hooks.
#[expect(clippy::expect_used, reason = "a repository that cannot be set up must fail the test that needs it")]
fn take_hooks_from_the_work_tree(repository: &TestRepository) {
    repository.git(["config", "core.hooksPath", "hooks"]).expect("git works");
}

/// Covers GITBASE-102, "A checkout that was harmless when it was asked for", with MCPOPTIONS-041: a document that is edited before Git starts makes the
/// checkout need Discard Unsaved Work.
#[test]
fn checkout_branch_when_a_document_is_edited_before_its_turn_should_need_discard_unsaved_work() {
    // Arrange
    let mut shell = shell_without_changes();
    let document = open_changed(&mut shell, "a.txt");
    document.update(&mut shell.context, |view, context| view.set_dirty(false, context));

    // Act
    let outcome = start_as_agent(&shell, "git.checkout-branch", &[("branch", "feature")]);
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    let started = next(&shell);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(started, None);
    assert!(problem_of(&shell, &outcome).contains("needs the permission Discard Unsaved Work"), "{}", problem_of(&shell, &outcome));
    assert!(shell.context.read(|app| document.read(app).has_unsaved_changes()));
}

/// Covers GITBASE-102, "The folders are checked with what has changed in the repository since": an agent's Stage of a folder waits while a file from outside
/// its folders is moved into that folder.
#[test]
fn stage_when_a_file_from_outside_was_moved_into_the_folder_before_its_turn_should_be_refused() {
    // Arrange
    let moved = ChangedFile {
        old_path: Some(RepositoryPath::from_bytes(b"Other/moved.txt".to_vec())),
        ..changed("Shop/moved.txt", ChangeSection::Changes, ChangeKind::Renamed)
    };
    for (added, expected) in [(moved, None), (modified("Shop/more.txt"), Some("stage Shop/first.txt"))] {
        let mut changes = window_above_the_solution(vec![modified("Shop/first.txt")]);
        let shell = &mut changes.git.shell;
        shell.run("git.stage", &[("path", &path_in_repository("Shop/first.txt"))]);
        let outcome = run_as_agent(shell, None, &[], "git.stage", &[("path", &path_in_repository("Shop"))]);
        let later = snapshot_of(RepositorySnapshotOverrides {
            top_folder: Override::Fixed(work_path("..")),
            files: Override::Fixed(vec![modified("Shop/first.txt"), added]),
            ..RepositorySnapshotOverrides::default()
        });

        shell.refresh();
        shell.answer_reads(&later);

        // Act
        let ended = shell.end_next_operation(OperationOutcome::Succeeded { commit: None }, &later);
        let started = next(shell);

        // Assert
        assert_eq!(ended, Ok(()), "case: {expected:?}");
        assert_eq!(started.as_deref(), expected, "{outcome:?}");
        assert_eq!(problem_of(shell, &outcome).contains(OUTSIDE_REFUSAL), expected.is_none(), "case: {expected:?}");
    }
}

/// Covers GITBASE-102, "When another solution or repository is shown by then, nothing is done".
#[test]
fn checkout_branch_when_the_solution_is_closed_before_its_turn_should_start_nothing() {
    // Arrange
    let mut shell = shell_without_changes();

    // Act
    let outcome = start_as_agent(&shell, "git.checkout-branch", &[("branch", "feature")]);
    shell.close_solution();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(next(&shell), None);
}

/// Covers GITBASE-102, "before a document is saved for it", and MCPOPTIONS-043: when MCP is off by its turn, an agent's Stage All saves nothing and says why,
/// in the state, the message bar and the status bar. Otherwise it saves without asking, as the setting says.
#[test]
fn stage_all_when_mcp_is_switched_off_before_its_turn_should_save_nothing_and_say_so() {
    for is_on in [false, true] {
        // Arrange
        let mut shell = window_above_the_solution(vec![modified("Shop/first.txt")]).git.shell;
        let document = open_changed(&mut shell, "first.txt");
        shell.context.update(|app| SettingsRegistry::set(app, &ASK_BEFORE_USING_UNSAVED_FILES, false));

        // Act
        let outcome = start_as_agent(&shell, "git.stage-all", &[]);
        shell.context.update(|app| switch_mcp(app, is_on));
        let started = next(&shell);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "MCP on: {is_on}: {outcome:?}");
        assert_eq!((started.is_some(), shell.context.read(|app| document.read(app).has_unsaved_changes())), (is_on, !is_on), "MCP on: {is_on}");
        let told = [problem_of(&shell, &outcome), message_text(&shell), shell.context.read(StatusMessage::text).to_string()];
        assert!(told.iter().all(|text| text.contains("This did not run. MCP was switched off meanwhile.") != is_on), "MCP on: {is_on}: {told:?}");
    }
}

/// Covers MCPOPTIONS-043 with GITBASE-101 and GITBASE-102: when MCP is off by the turn of an agent's Stage All, that is the reason it gets, also where a hook
/// that it could change would need Run Programs. While MCP is on, it is told of the permission.
#[test]
fn stage_all_when_mcp_is_off_by_its_turn_and_there_are_hooks_should_say_that_mcp_was_switched_off() {
    for (is_on, expected) in [(false, "This did not run. MCP was switched off meanwhile."), (true, NEEDS_RUN_PROGRAMS)] {
        // Arrange
        let repository = repository_with_two_branches();
        repository.write("a.txt", "changed\n").expect("the folder is writable");
        take_hooks_from_the_work_tree(&repository);
        let shell = shell_with_repository(&repository);

        // Act
        let outcome = start_as_agent(&shell, "git.stage-all", &[]);
        shell.context.update(|app| switch_mcp(app, is_on));
        shell.wait_until("the operation has ended", |waiting| !problem_of(waiting, &outcome).is_empty());

        // Assert
        assert!(problem_of(&shell, &outcome).contains(expected), "MCP on: {is_on}: {}", problem_of(&shell, &outcome));
        assert_eq!(repository.git(["diff", "--cached", "--name-only"]).expect("git works"), "", "MCP on: {is_on}: something was staged for the agent");
    }
}

/// Covers MCPOPTIONS-043 with GITBASE-101, "An agent's answer": when MCP is off once it is known that the hooks lie in the work tree, the agent whose answer is
/// not followed is told that, and not of a permission.
#[test]
fn answer_question_when_mcp_is_switched_off_while_the_hooks_are_looked_up_should_say_so_and_save_nothing() {
    // Arrange
    let repository = repository_with_two_branches();
    repository.write("a.txt", "changed\n").expect("the folder is writable");
    take_hooks_from_the_work_tree(&repository);
    let mut shell = shell_with_repository(&repository);
    let document = shell.open_document(&repository.path("a.txt"));
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    shell.run("git.stage-all", &[]);
    let number = question(&shell).get("id").map_or_default(Value::to_string);

    // Act
    let outcome = start_as_agent(&shell, "window.answer-question", &[("question", &number), ("answer", "save")]);
    shell.context.update(|app| switch_mcp(app, false));
    shell.wait_until("the answer was refused", |waiting| message_text(waiting).contains("This did not run."));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(message_text(&shell).contains("MCP was switched off meanwhile."), "{}", message_text(&shell));
    assert!(shell.context.read(|app| document.read(app).has_unsaved_changes()), "a document was saved for the agent");
}

/// Covers GITBASE-101, "An agent's answer": an agent's Save to a person's question is refused before anything is saved while the hooks lie in the work tree,
/// and the question is open again, so that the person's Save goes on.
#[test]
fn answer_question_when_an_agent_could_change_the_hooks_should_save_nothing_and_ask_the_person_again() {
    // Arrange
    let repository = repository_with_two_branches();
    repository.write("a.txt", "changed\n").expect("the folder is writable");
    take_hooks_from_the_work_tree(&repository);
    let mut shell = shell_with_repository(&repository);
    let document = shell.open_document(&repository.path("a.txt"));
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    shell.run("git.stage-all", &[]);
    let asked = question(&shell);

    // Act
    let _answered = answer_as_agent(&shell, &[], "save");
    shell.wait_until("the answer was refused", |waiting| message_text(waiting).contains(NEEDS_RUN_PROGRAMS));
    let again = question(&shell);
    let is_unsaved = shell.context.read(|app| document.read(app).has_unsaved_changes());
    let staged = repository.git(["diff", "--cached", "--name-only"]).expect("git works");
    let number = again.get("id").map_or_default(Value::to_string);
    let answered = shell.run("window.answer-question", &[("question", &number), ("answer", "save")]);
    finish_all(&mut shell);

    // Assert
    assert!(is_unsaved, "a document was saved for the agent");
    assert_eq!(staged, "", "something was staged for the agent");
    assert_eq!([again.get("kind"), again.get("causedBy")], [asked.get("kind"), Some(&json!("user"))], "{again}");
    assert_ne!(again.get("id"), asked.get("id"), "the question was closed and asked again");
    assert_eq!(answered, CommandOutcome::Completed);
    assert_eq!(repository.git(["diff", "--cached", "--name-only"]).expect("git works").trim(), "a.txt", "the person's answer goes on");
}

/// Covers GITBASE-101, "An agent's answer", for a hook in Git's own data folder: no agent can change it, but it often calls files of the work tree. So an
/// agent's Save is refused as well, and the question is open again.
#[test]
fn answer_question_when_a_hook_lies_in_the_data_folder_of_git_should_save_nothing_and_ask_the_person_again() {
    // Arrange
    let repository = repository_with_two_branches();
    repository.write("a.txt", "changed\n").expect("the folder is writable");
    let marker = repository.root().join("hook-ran");
    write_hook(&repository.path(".git/hooks"), &marker).expect("the hook can be written");
    let mut shell = shell_with_repository(&repository);
    let document = shell.open_document(&repository.path("a.txt"));
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    shell.run("git.stage-all", &[]);
    let asked = question(&shell);

    // Act
    let _answered = answer_as_agent(&shell, &[], "save");
    shell.wait_until("the answer has come to its end", |waiting| {
        message_text(waiting).contains(NEEDS_RUN_PROGRAMS) || !waiting.context.read(|app| document.read(app).has_unsaved_changes())
    });
    finish_all(&mut shell);
    let again = question(&shell);

    // Assert
    assert!(shell.context.read(|app| document.read(app).has_unsaved_changes()), "a document was saved for the agent");
    assert_eq!(repository.git(["diff", "--cached", "--name-only"]).expect("git works"), "", "something was staged for the agent");
    assert!(!marker.exists(), "the hook ran for the agent");
    assert_eq!([again.get("kind"), again.get("causedBy")], [asked.get("kind"), Some(&json!("user"))], "{again}");
    assert_ne!(again.get("id"), asked.get("id"), "the question was closed and asked again");
}

/// Covers GITBASE-101, "An agent's answer", for the question before commits are left on no branch (GITBRANCH-033): without Run Programs the person is asked
/// again and the commit stays checked out.
#[test]
fn answer_question_when_an_agent_leaves_commits_and_could_change_the_hooks_should_ask_the_person_again() {
    // Arrange
    let repository = example_repository();
    repository.git(["checkout", "--quiet", "--detach", "HEAD"]).expect("a commit is checked out instead of a branch");
    repository.commit_file("detached.txt", "detached\n").expect("a commit is made on no branch");
    let commit = repository.git(["rev-parse", "HEAD"]).expect("git works");
    take_hooks_from_the_work_tree(&repository);
    let mut window = RepositoryWindow::open(repository).expect("the window opens");
    window.wait_state("git.branches", |state| {
        state.get("isReading") == Some(&json!(false)) && state.get("branchCount").and_then(Value::as_u64).is_some_and(|count| count > 0)
    });
    window.run("git.checkout-branch", &[("branch", "main")]);
    let asked = window.wait_question("git.checkout-leaving-commits");

    // Act
    let _answered = answer_as_agent(&window.git.shell, &[DISCARD_UNSAVED_WORK.name], "checkout");
    window.git.shell.wait_until("the answer was refused", |waiting| message_text(waiting).contains(NEEDS_RUN_PROGRAMS));
    let again = window.question();

    // Assert
    assert_eq!(again.get("kind"), asked.get("kind"), "{again}");
    assert_ne!(again.get("id"), asked.get("id"), "{again}");
    assert_eq!(window.repo.git(["rev-parse", "HEAD"]).ok(), Some(commit), "nothing was checked out");
}

/// Covers GITBASE-101, "An agent's answer", from its other side: Git's own data folder without a hook does not stand in the way of an agent's answer, and no
/// question comes again.
#[test]
fn answer_question_when_no_agent_can_change_the_hooks_should_go_on() {
    // Arrange
    let repository = repository_with_two_branches();
    repository.write("a.txt", "changed\n").expect("the folder is writable");
    let mut shell = shell_with_repository(&repository);
    let document = shell.open_document(&repository.path("a.txt"));
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    shell.run("git.stage-all", &[]);

    // Act
    let answered = answer_as_agent(&shell, &[], "save");
    shell.wait_until("the operation has ended", |waiting| {
        let operations = waiting.repository().get("operations").and_then(Value::as_array).cloned().unwrap_or_default();
        operations.iter().any(|operation| operation.get("result") != Some(&json!("running")))
    });
    finish_all(&mut shell);

    // Assert
    assert_eq!(answered, CommandOutcome::Completed);
    assert!(!is_asking(&shell));
    assert!(!shell.context.read(|app| document.read(app).has_unsaved_changes()));
    assert_eq!(repository.git(["diff", "--cached", "--name-only"]).expect("git works").trim(), "a.txt");
}

/// Covers GITBASE-102 for a new branch, which needs Discard Unsaved Work only when making it checks out another place over changes: a document is edited before
/// the operation starts.
#[test]
fn new_branch_when_a_document_is_edited_before_its_turn_should_need_the_permission_only_for_a_checkout_of_another_place() {
    for (base, checkout, is_refused) in [("feature", "true", true), ("feature", "false", false), ("main", "true", false)] {
        // Arrange
        let mut shell = shell_without_changes();
        let document = open_changed(&mut shell, "a.txt");
        document.update(&mut shell.context, |view, context| view.set_dirty(false, context));

        // Act
        let outcome = start_as_agent(&shell, "git.new-branch", &[("name", "topic"), ("based-on", base), ("checkout", checkout)]);
        document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
        let started = next(&shell);

        // Assert
        assert_eq!(started.is_none(), is_refused, "case: {base}, {checkout}: {outcome:?}");
        assert_eq!(problem_of(&shell, &outcome).contains("Discard Unsaved Work"), is_refused, "case: {base}, {checkout}");
    }
}

/// Covers GITBASE-101 for the question that comes after Git has refused a checkout with changes in the way (GITBRANCH-022): the operation that an agent's
/// answer starts is refused at its turn, nothing is stashed, and the question does not come again.
#[test]
fn answer_question_when_an_agent_stashes_for_a_checkout_and_could_change_the_hooks_should_stash_nothing() {
    // Arrange
    let repository = repository_with_two_branches();
    repository.write("a.txt", "changed\n").expect("the folder is writable");
    take_hooks_from_the_work_tree(&repository);
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);
    shell.run("git.checkout-branch", &[("branch", "feature")]);
    shell.wait_until("Git refused the checkout", is_asking);
    let asked = question(&shell);

    // Act
    let _answered = answer_as_agent(&shell, &[DISCARD_UNSAVED_WORK.name], "stash-leave");
    shell.wait_until("the answer was refused", |waiting| message_text(waiting).contains(NEEDS_RUN_PROGRAMS));
    finish_all(&mut shell);

    // Assert
    assert_eq!(asked.get("kind"), Some(&json!("git.checkout-with-changes")), "{asked}");
    assert!(!is_asking(&shell));
    let state = ["stash list", "rev-parse --abbrev-ref HEAD"].map(|command| repository.git(command.split(' ')).expect("git works").trim().to_owned());
    assert_eq!(state, [String::new(), "main".to_owned()]);
}

/// Writes a hook into `folder` that Git runs after staging, and that leaves the file `marker`.
fn write_hook(folder: &Path, marker: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let hook = folder.join("post-index-change");
    fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", marker.to_string_lossy().replace('\\', "/")))?;
    make_executable(&hook);
    Ok(())
}

/// Covers GITBASE-101, "What was looked at is what counts": once the folder of the hooks was found, a configuration that names another one changes nothing.
#[test]
fn with_hooks_from_when_the_configuration_names_another_folder_should_run_only_the_hooks_of_the_given_one() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write("a.txt", "a\n").expect("the folder is writable");
    let [found, named] = ["found", "named"].map(|name| repository.root().join(name));
    let [found_marker, named_marker] = ["found-ran", "named-ran"].map(|name| repository.root().join(name));
    write_hook(&found, &found_marker).expect("the hook can be written");
    write_hook(&named, &named_marker).expect("the hook can be written");
    repository.git(["config", "core.hooksPath", &found.to_string_lossy().replace('\\', "/")]).expect("git works");
    let folder = repository.program().hooks_folder(&repository.folder()).expect("git says where the hooks lie");
    let runner = repository.program().with_hooks_from(&folder);
    repository.git(["config", "core.hooksPath", &named.to_string_lossy().replace('\\', "/")]).expect("git works");

    // Act
    let staging = GitOperation::Stage { paths: vec![RepositoryPath::from_bytes(b"a.txt".to_vec())] };
    let outcome = runner.start_operation(&repository.folder(), staging).outcome.recv_blocking();

    // Assert
    assert!(matches!(outcome, Ok(OperationOutcome::Succeeded { .. })), "{outcome:?}");
    assert_eq!((found_marker.exists(), named_marker.exists()), (true, false));
}
