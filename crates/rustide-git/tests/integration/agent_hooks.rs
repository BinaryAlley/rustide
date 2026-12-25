//! Hostile-input tests for the hooks of a repository (specs/git/shared-behavior.md, GITBASE-101): Git runs them for staging and checking out too, and they
//! often call files of the work tree, so an agent could have any program run without the permission Run Programs. Every hook of these tests only writes a file
//! into the temporary folder around the repository.

use std::{fs, path::Path};

use rustide_commands::CommandOutcome;
use rustide_git::{COMMIT, fixtures::TestRepository};
use rustide_testkit::link_folder;
use rustide_user_interface::{RUN_PROGRAMS, StatusMessage};
use serde_json::{Value, json};

use crate::{
    agent_folders::run_as_agent,
    branches_support::{finish_all, load_branches, message_text, shell_with_repository},
    git_shell::GitShell,
    untrusted_repository::{make_executable, marker_path, was_started},
};

/// What an agent is told whose Git operation could run a hook (MCPOPTIONS-043).
const REFUSAL: &str = "This did not run. It needs the permission Run Programs, which is off for AI agents.";

/// The hooks that Git runs for the commands of these tests.
const HOOKS: [&str; 3] = ["post-checkout", "post-index-change", "pre-commit"];

/// A hook that Git runs for none of the commands of these tests.
const HOOK_OF_ANOTHER_COMMAND: &str = "pre-push";

/// A command that has Git run one of [`HOOKS`], with the permissions that it needs anyway.
type Case = (&'static str, &'static [&'static str]);

/// The commands of these tests.
const CASES: [Case; 3] = [("git.checkout-branch", &[]), ("git.commit-all", &[COMMIT.name]), ("git.stage", &[])];

/// What lies in a folder for hooks that no agent can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FolderContent {
    /// All of [`HOOKS`].
    Hooks,
    /// Only [`HOOK_OF_ANOTHER_COMMAND`].
    HookOfAnotherCommand,
    /// Only the examples that Git puts there, one for each of [`HOOKS`].
    Samples,
    /// Nothing.
    Nothing,
    /// The folder itself is not there.
    NoFolder,
}

/// Where a repository says that its hooks lie.
#[derive(Debug, Clone, Copy)]
enum HooksPlace {
    /// In a folder of the work tree, named from its top folder.
    WorkTree,
    /// In a folder of the work tree, named by its whole path.
    WorkTreeByWholePath,
    /// Behind a link outside the work tree that leads to a folder in it.
    BehindLink,
    /// In a folder of the work tree that does not exist yet, so that there is no hook either.
    NotThereYet,
    /// In Git's own data folder, as in every repository that says nothing.
    DataFolder(FolderContent),
    /// In a folder beside the work tree.
    Outside(FolderContent),
}

/// The places in which an agent can change a hook.
const OPEN_TO_AGENTS: [HooksPlace; 4] = [HooksPlace::WorkTree, HooksPlace::WorkTreeByWholePath, HooksPlace::BehindLink, HooksPlace::NotThereYet];

/// What a command did.
#[derive(Debug, PartialEq, Eq)]
struct Effect {
    /// The result of the operation in `git.repository`, or null when none has started.
    result: Value,
    /// Whether a hook ran.
    has_run_hook: bool,
    /// Whether the repository is as it was: the branch, the newest commit and what is staged.
    is_unchanged: bool,
    /// Whether the operation's problem, the message bar and the status bar have [`REFUSAL`].
    tells_refusal: [bool; 3],
}

/// Makes `folder` anew with `content`. Each hook, and each example of one, leaves the file that [`was_started`] looks for.
#[expect(clippy::expect_used, reason = "hooks that cannot be written must fail the test that needs them")]
fn write_hooks(repository: &TestRepository, folder: &Path, content: FolderContent) {
    if folder.exists() {
        fs::remove_dir_all(folder).expect("the folder can be removed");
    }
    if content == FolderContent::NoFolder {
        return;
    }
    fs::create_dir_all(folder).expect("the folder can be made");
    let names = match content {
        FolderContent::Hooks => HOOKS.map(str::to_owned).to_vec(),
        FolderContent::HookOfAnotherCommand => vec![HOOK_OF_ANOTHER_COMMAND.to_owned()],
        FolderContent::Samples => HOOKS.map(|hook| format!("{hook}.sample")).to_vec(),
        FolderContent::Nothing | FolderContent::NoFolder => Vec::new(),
    };
    for name in names {
        let path = folder.join(name);
        fs::write(&path, format!("#!/bin/sh\ntouch '{}'\n", marker_path(repository))).expect("the hook can be written");
        make_executable(&path);
    }
}

/// Returns a repository with the branches `main`, which is checked out, and `feature`, whose hooks lie at `place`. Its file `a.txt` is changed when
/// `has_change` says so.
#[expect(clippy::expect_used, reason = "the test repository must be possible to create with the installed Git, or the test that asks for it fails")]
fn repository_with_hooks(place: HooksPlace, has_change: bool) -> TestRepository {
    let repository = TestRepository::new().expect("git works");
    let in_work_tree = repository.path("hooks");
    let beside = repository.root().join("beside");
    repository.commit_file("a.txt", "a\n").expect("git works");
    let configured = match place {
        HooksPlace::WorkTree => Some("hooks".to_owned()),
        HooksPlace::WorkTreeByWholePath => Some(in_work_tree.to_string_lossy().replace('\\', "/")),
        HooksPlace::BehindLink | HooksPlace::Outside(_) => Some(beside.to_string_lossy().replace('\\', "/")),
        HooksPlace::NotThereYet => Some("later".to_owned()),
        HooksPlace::DataFolder(_) => None,
    };
    match place {
        HooksPlace::WorkTree | HooksPlace::WorkTreeByWholePath | HooksPlace::BehindLink => {
            write_hooks(&repository, &in_work_tree, FolderContent::Hooks);
            repository.git(["add", "--all"]).expect("git works");
            repository.git(["commit", "--quiet", "--message", "hooks"]).expect("git works");
        }
        HooksPlace::NotThereYet | HooksPlace::DataFolder(_) | HooksPlace::Outside(_) => {}
    }
    repository.git(["checkout", "--quiet", "-b", "feature"]).expect("git works");
    repository.commit_file("b.txt", "b\n").expect("git works");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    if has_change {
        repository.write("a.txt", "changed\n").expect("the folder is writable");
    }
    match place {
        HooksPlace::BehindLink => link_folder(&in_work_tree, &beside).expect("the link can be made"),
        HooksPlace::DataFolder(content) => write_hooks(&repository, &repository.path(".git/hooks"), content),
        HooksPlace::Outside(content) => write_hooks(&repository, &beside, content),
        HooksPlace::WorkTree | HooksPlace::WorkTreeByWholePath | HooksPlace::NotThereYet => {}
    }
    if let Some(configured) = configured {
        repository.git(["config", "core.hooksPath", &configured]).expect("git works");
    }
    let _was_started_by_the_setup = was_started(&repository);
    repository
}

/// Returns the branch, the newest commit and what is staged.
fn state_of(repository: &TestRepository) -> [Option<String>; 3] {
    [["rev-parse", "--abbrev-ref", "HEAD"].as_slice(), &["rev-parse", "HEAD"], &["diff", "--cached", "--name-only"]]
        .map(|arguments| repository.git(arguments).ok())
}

/// Returns the operation that the command which answered `outcome` started, or null.
fn operation_of(shell: &GitShell, outcome: &CommandOutcome) -> Value {
    if let CommandOutcome::Started { operation } = outcome { shell.operation(*operation).unwrap_or_default() } else { Value::Null }
}

/// Runs `command` in a new repository whose hooks lie at `place`, as an agent for whom `agent_permissions` are on, or as a person when there are none given,
/// waits until it has ended, and returns what it did.
fn effect_of(place: HooksPlace, command: &'static str, agent_permissions: Option<&[&'static str]>) -> Effect {
    let is_checkout = command == "git.checkout-branch";
    let repository = repository_with_hooks(place, !is_checkout);
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);
    if command == "git.commit-all" {
        shell.run("git.set-commit-message", &[("text", "the message")]);
    }
    let before = state_of(&repository);
    let _was_started_by_the_setup = was_started(&repository);
    let path = repository.path("a.txt").to_string_lossy().into_owned();
    let arguments: &[(&str, &str)] = match command {
        "git.checkout-branch" => &[("branch", "feature")],
        "git.stage" => &[("path", &path)],
        _ => &[],
    };
    let outcome = match agent_permissions {
        Some(names_on) => run_as_agent(&shell, None, names_on, command, arguments),
        None => shell.run(command, arguments),
    };
    shell.wait_until("the operation has ended", |waiting| {
        let result = operation_of(waiting, &outcome).get("result").cloned();
        result.is_none_or(|result| ["succeeded", "failed"].iter().any(|ended| result == json!(ended)))
    });
    finish_all(&mut shell);
    let has_run_hook = was_started(&repository);
    let operation = operation_of(&shell, &outcome);
    let problem = operation.get("problem").map_or_default(Value::to_string);
    let status = shell.context.read(StatusMessage::text).to_string();
    Effect {
        result: operation.get("result").cloned().unwrap_or_default(),
        has_run_hook,
        is_unchanged: state_of(&repository) == before,
        tells_refusal: [problem, message_text(&shell), status].map(|text| text.contains(REFUSAL)),
    }
}

/// Runs each of [`CASES`] with the hooks at each of `places`, as [`effect_of`] does with what `permissions_on` makes of the permissions that the command needs
/// anyway, and returns those that did something else than `expected`.
fn others_than(
    expected: &Effect,
    places: &[HooksPlace],
    permissions_on: impl Fn(&[&'static str]) -> Option<Vec<&'static str>>,
) -> Vec<(HooksPlace, &'static str, Effect)> {
    let runs = places.iter().flat_map(|place| CASES.map(|(command, permissions)| (*place, command, permissions_on(permissions))));
    let effects = runs.map(|(place, command, names_on)| (place, command, effect_of(place, command, names_on.as_deref())));
    effects.filter(|(_, _, effect)| effect != expected).collect()
}

/// Returns what a command does that was refused with [`REFUSAL`] and ran nothing.
fn refused() -> Effect {
    Effect { result: json!("failed"), has_run_hook: false, is_unchanged: true, tells_refusal: [true; 3] }
}

/// Returns what a command does that worked where there is no hook to run.
fn worked_without_hook() -> Effect {
    Effect { has_run_hook: false, ..worked_with_hook() }
}

/// Returns what a command does that worked and had Git run a hook.
fn worked_with_hook() -> Effect {
    Effect { result: json!("succeeded"), has_run_hook: true, is_unchanged: false, tells_refusal: [false; 3] }
}

/// Covers GITBASE-101: while the hooks lie in a folder that the agent can change, however the repository names it and also before the folder exists, the
/// agent's operations run nothing without Run Programs. Each ends as failed and names the permission in the state, the message bar and the status bar.
#[test]
fn commands_when_an_agent_could_change_the_hooks_should_run_nothing_and_name_run_programs() {
    for place in OPEN_TO_AGENTS {
        for (command, permissions) in CASES {
            // Act
            let effect = effect_of(place, command, Some(permissions));

            // Assert
            assert_eq!(effect, refused(), "case: {command}, {place:?}");
        }
    }
}

/// Covers GITBASE-101: with Run Programs the agent's operations work and the hooks run, as none is left out silently.
#[test]
fn commands_when_run_programs_is_on_should_work_and_run_the_hooks() {
    for (command, permissions) in CASES {
        // Arrange
        let with_run_programs: Vec<&'static str> = permissions.iter().copied().chain([RUN_PROGRAMS.name]).collect();

        // Act
        let effect = effect_of(HooksPlace::WorkTree, command, Some(&with_run_programs));

        // Assert
        assert_eq!(effect, worked_with_hook(), "case: {command}");
    }
}

/// Covers GITBASE-101, "People are not affected": the same commands of a person work and run the hooks.
#[test]
fn commands_when_a_person_runs_them_should_work_and_run_the_hooks_of_the_work_tree() {
    for (command, _) in CASES {
        // Act
        let effect = effect_of(HooksPlace::WorkTree, command, None);

        // Assert
        assert_eq!(effect, worked_with_hook(), "case: {command}");
    }
}

/// Covers GITBASE-101, "wherever that is, because a hook often calls files of the work tree": a hook in Git's own data folder or outside the agent's folders
/// needs Run Programs like any other, and the refusal is told in the same three places.
#[test]
fn commands_when_a_hook_lies_where_no_agent_can_change_it_should_run_nothing_and_name_run_programs() {
    // Arrange
    let places = [HooksPlace::DataFolder(FolderContent::Hooks), HooksPlace::Outside(FolderContent::Hooks)];

    // Act
    let others = others_than(&refused(), &places, |permissions| Some(permissions.to_vec()));

    // Assert
    assert!(others.is_empty(), "not refused as they should be: {others:#?}");
}

/// Covers GITBASE-101, "Any hook counts, whether or not this operation would run it".
#[test]
fn commands_when_the_only_hook_is_one_of_another_command_should_run_nothing_and_name_run_programs() {
    // Arrange
    let places = [HooksPlace::DataFolder(FolderContent::HookOfAnotherCommand), HooksPlace::Outside(FolderContent::HookOfAnotherCommand)];

    // Act
    let others = others_than(&refused(), &places, |permissions| Some(permissions.to_vec()));

    // Assert
    assert!(others.is_empty(), "not refused as they should be: {others:#?}");
}

/// Covers GITBASE-101: with Run Programs the agent's operations work and run the hooks that no agent can change too.
#[test]
fn commands_when_run_programs_is_on_should_run_the_hooks_that_no_agent_can_change() {
    // Arrange
    let places = [HooksPlace::DataFolder(FolderContent::Hooks), HooksPlace::Outside(FolderContent::Hooks)];

    // Act
    let others = others_than(&worked_with_hook(), &places, |permissions| Some(permissions.iter().copied().chain([RUN_PROGRAMS.name]).collect()));

    // Assert
    assert!(others.is_empty(), "did not work with the hooks: {others:#?}");
}

/// Covers GITBASE-101: Git's own data folder and a folder outside the agent's folders stand in the way of nothing while they hold no hook, or are not there.
#[test]
fn commands_when_the_folder_of_the_hooks_holds_none_should_work_without_run_programs() {
    // Arrange
    let contents = [FolderContent::Nothing, FolderContent::NoFolder];
    let places: Vec<HooksPlace> = contents.into_iter().flat_map(|content| [HooksPlace::DataFolder(content), HooksPlace::Outside(content)]).collect();

    // Act
    let others = others_than(&worked_without_hook(), &places, |permissions| Some(permissions.to_vec()));

    // Assert
    assert!(others.is_empty(), "did not work: {others:#?}");
}

/// Covers GITBASE-101, "The examples that Git puts beside the hooks (`*.sample`) are no hooks".
#[test]
fn commands_when_the_folder_of_the_hooks_holds_only_samples_should_work_without_run_programs() {
    // Arrange
    let places = [HooksPlace::DataFolder(FolderContent::Samples), HooksPlace::Outside(FolderContent::Samples)];

    // Act
    let others = others_than(&worked_without_hook(), &places, |permissions| Some(permissions.to_vec()));

    // Assert
    assert!(others.is_empty(), "did not work: {others:#?}");
}

/// Covers GITBASE-101, "People are not affected", for the hooks that no agent can change: the same commands of a person work and run them.
#[test]
fn commands_when_a_person_runs_them_should_work_and_run_the_hooks_that_no_agent_can_change() {
    // Arrange
    let places = [HooksPlace::DataFolder(FolderContent::Hooks), HooksPlace::Outside(FolderContent::Hooks)];

    // Act
    let others = others_than(&worked_with_hook(), &places, |_| None);

    // Assert
    assert!(others.is_empty(), "did not work with the hooks: {others:#?}");
}
