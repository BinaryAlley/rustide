//! Unit tests for the look at where the hooks of a repository lie.

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_testkit::link_folder;
use rustide_user_interface::{AgentFolders, CommandDispatcher, FileAccess, FolderPlace};
use tempfile::TempDir;

use crate::{
    fixtures::{FakeOperationRunner, TestRepository},
    repository_hooks::{hooks_kept_from_agent, hooks_setting, read_hooks_folder},
};

/// Returns what an agent may use whose connection was given `folders`, and nothing else.
fn access_of_an_agent_given(folders: &[&Path]) -> FileAccess {
    let context = TestAppContext::single();
    let connection = AgentConnectionId::new(1);
    context.update(|app| {
        AgentFolders::give(app, connection, folders.iter().map(|folder| FolderPlace::new(folder.to_path_buf())).collect());
        CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(connection)), |agent_app| FileAccess::now(agent_app))
    })
}

/// Returns a folder with the work tree `Shop`, which has the folders `.git/hooks`, `App`, the agent's, and `hooks`, and beside it the folders `beside` and
/// `given`, the agent's too.
fn folders() -> TempDir {
    let root = tempfile::tempdir().expect("a temporary folder is made");
    for name in ["Shop/.git/hooks", "Shop/App/hooks", "Shop/hooks", "beside", "given"] {
        fs::create_dir_all(root.path().join(name)).expect("the folder can be made");
    }
    root
}

/// Returns the folder of the hooks in the work tree `Shop` of `root` when Git names `hooks` for it, it holds none and the agent cannot put any there.
fn kept(root: &TempDir, hooks: Result<PathBuf, String>) -> Option<PathBuf> {
    let work_tree = root.path().join("Shop");
    let access = access_of_an_agent_given(&[&work_tree.join("App"), &root.path().join("given")]);
    hooks_kept_from_agent(&FakeOperationRunner::default().with_hooks_folder(hooks), &work_tree, &access)
}

/// Covers GITBASE-101, "What the agent may change": only hooks in Git's own data folder and outside of the work tree and the agent's folders are kept from an
/// agent, whether the folder is there or not.
#[test]
fn hooks_kept_from_agent_when_hooks_lie_in_different_places_should_return_only_folders_the_agent_cannot_change() {
    let root = folders();
    link_folder(&root.path().join("Shop").join("hooks"), &root.path().join("link")).expect("the link can be made");
    let cases = [
        ("Git's data folder", "Shop/.git/hooks", true),
        ("beside the work tree", "beside", true),
        ("beside the work tree and not there", "beside/later", true),
        ("the agent's folder in the work tree", "Shop/App/hooks", false),
        ("the work tree outside the agent's folder", "Shop/hooks", false),
        ("the work tree and not there", "Shop/later", false),
        ("the work tree through Git's data folder", "Shop/.git/../hooks", false),
        ("a folder given to the agent", "given", false),
        ("behind a link", "link", false),
    ];
    for (case, name, is_kept) in cases {
        // Act
        let folder = kept(&root, Ok(root.path().join(name)));

        // Assert
        assert_eq!(folder.is_some(), is_kept, "case: {case}");
        if let Some(folder) = folder {
            assert!(!folder.to_string_lossy().starts_with(r"\\?\"), "case: {case}: {}", folder.display());
            assert_eq!(folder.file_name(), Path::new(name).file_name(), "case: {case}");
        }
    }
}

/// Covers GITBASE-101, "When Rustide cannot find out where the hooks lie".
#[test]
fn hooks_kept_from_agent_when_git_does_not_answer_should_return_none() {
    // Act
    let folder = kept(&folders(), Err("Git did not answer.".to_owned()));

    // Assert
    assert_eq!(folder, None);
}

/// Covers GITBASE-101, "when a hook lies where Git takes them from, wherever that is": any hook counts, and Git's examples, a missing folder and a file in
/// place of the folder are none.
#[test]
fn hooks_kept_from_agent_when_the_folder_holds_something_should_return_it_only_without_a_hook() {
    for place in ["Shop/.git/hooks", "beside"] {
        for (names, is_kept) in [
            ([].as_slice(), true),
            (&["pre-commit.sample", "pre-push.sample"], true),
            (&["pre-commit.sample", "pre-push"], false),
            (&["pre-commit"], false),
            (&["pre-commit.exe"], false),
        ] {
            // Arrange
            let root = folders();
            let hooks = root.path().join(place);
            for name in names {
                fs::write(hooks.join(name), "#!/bin/sh\n").expect("the file can be written");
            }

            // Act
            let folder = kept(&root, Ok(hooks));

            // Assert
            assert_eq!(folder.is_some(), is_kept, "case: {names:?} in {place}");
        }
    }
}

/// Covers GITBASE-101: a file where the folder of the hooks would be holds none.
#[test]
fn hooks_kept_from_agent_when_a_file_is_in_place_of_the_folder_should_return_it() {
    // Arrange
    let root = folders();
    let file = root.path().join("beside").join("hooks");
    fs::write(&file, "").expect("the file can be written");

    // Act
    let folder = kept(&root, Ok(file));

    // Assert
    assert!(folder.is_some());
}

/// Covers GITBASE-101 for a hook that is a link: it counts wherever it leads, and an example does not.
#[test]
fn hooks_kept_from_agent_when_a_hook_is_a_link_should_return_none_wherever_it_leads() {
    for (name, target, is_kept) in [("pre-commit", "Shop/hooks", false), ("pre-commit", "beside", false), ("pre-commit.sample", "Shop/hooks", true)] {
        // Arrange
        let root = folders();
        let hooks = root.path().join("Shop").join(".git").join("hooks");
        link_folder(&target.split('/').fold(root.path().to_path_buf(), |path, part| path.join(part)), &hooks.join(name)).expect("the link can be made");

        // Act
        let folder = kept(&root, Ok(hooks));

        // Assert
        assert_eq!(folder.is_some(), is_kept, "case: {name} to {target}");
    }
}

/// Covers GITBASE-101: the folder is the one of the configuration that counts, also of a file that the repository's configuration includes, and Git's own when
/// none names one.
#[test]
fn read_hooks_folder_when_configured_should_return_the_folder_that_git_uses() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    let read = || read_hooks_folder(&repository.program(), &repository.folder());

    // Act
    let unset = read();
    repository.write("shared.txt", "[core]\n\thooksPath = scripts\n").expect("the folder is writable");
    repository.git(["config", "include.path", "../shared.txt"]).expect("git works");
    let included = read();
    repository.git(["config", "--unset", "include.path"]).expect("git works");
    let whole = repository.root().join("beside");
    repository.git(["config", "core.hooksPath", &whole.to_string_lossy().replace('\\', "/")]).expect("git works");
    let absolute = read();

    // Assert
    assert_eq!([unset, included, absolute], [Ok(repository.path(".git/hooks")), Ok(repository.path("scripts")), Ok(whole)]);
}

/// Covers GITBASE-101: where there is no repository, nobody can say where its hooks lie.
#[test]
fn read_hooks_folder_when_there_is_no_repository_should_return_what_git_said() {
    // Arrange
    let repository = TestRepository::without_repository().expect("the folder can be made");

    // Act
    let folder = read_hooks_folder(&repository.program(), &repository.folder());

    // Assert
    assert!(folder.is_err_and(|problem| !problem.is_empty()));
}

/// Covers GITBASE-101, "What was looked at is what counts": the setting names the folder with slashes, as Git writes paths.
#[test]
fn hooks_setting_when_given_a_folder_should_name_it_with_slashes() {
    // Act
    let setting = hooks_setting(&Path::new("work").join("hooks"));

    // Assert
    assert_eq!(setting, OsString::from("core.hooksPath=work/hooks"));
}
