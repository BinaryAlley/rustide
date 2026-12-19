//! Unit tests for [`SearchAccess`].

use std::{fs, path::Path};

use gpui::TestAppContext;
use rustide_commands::CommandOrigin;
use rustide_platform::PathDestination;
use rustide_user_interface::{CommandDispatcher, FileAccess};
use tempfile::TempDir;

use crate::search_access::SearchAccess;

/// An agent.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// Returns what `origin` may use while no folder is closed.
fn files_of(origin: CommandOrigin) -> FileAccess {
    TestAppContext::single().update(|app| CommandDispatcher::run_for(app, origin, |origin_app| FileAccess::now(origin_app)))
}

/// Covers FINDFILES-064 and GITBASE-098: what counts is where the path leads, and a file that leads nowhere is closed.
#[test]
fn follow_when_an_agent_asks_should_allow_only_open_files_in_the_folder_of_the_solution() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    for folder in ["Shop", "Shop2", "Shop/.git"] {
        fs::create_dir_all(root.path().join(folder)).expect("the folder can be created");
        fs::write(root.path().join(folder).join("Cart.cs"), "").expect("the file can be written");
    }
    let shop = root.path().join("Shop");
    let cases = [
        ("a file in the folder", shop.join("Cart.cs"), true),
        ("a neighbor whose name begins alike", root.path().join("Shop2").join("Cart.cs"), false),
        ("a way out", shop.join("..").join("Shop2").join("Cart.cs"), false),
        ("Git's own folder", shop.join(".git").join("Cart.cs"), false),
    ];
    let access = SearchAccess::new(files_of(AGENT), Some(shop));
    access.prepare();
    let of_the_user = SearchAccess::new(files_of(CommandOrigin::User), None);

    for (case, path, expected) in cases {
        // Act
        let followed = access.follow(&path);

        // Assert
        assert_eq!(followed.is_ok(), expected, "{case}: {followed:?}");
        assert_eq!(followed.ok().flatten(), expected.then(|| PathDestination::of(&path)), "{case}");
        assert_eq!(of_the_user.follow(&path), Ok(None), "{case}");
    }
}

/// Covers FINDFILES-018 and FINDFILES-064: a path that names another computer is told by that, before anything is asked of it.
#[test]
fn follow_when_the_path_names_another_computer_should_refuse_an_agent_before_asking_there() {
    if !cfg!(windows) {
        return;
    }
    // Arrange
    let access = SearchAccess::new(files_of(AGENT), Some(r"C:\Shop".into()));
    let path = Path::new(r"\\127.0.0.1\no-such-share-of-rustide\Cart.cs");

    // Act
    let outcomes = [access.follow(path).map(drop), access.check_folder(path)];

    // Assert
    for outcome in outcomes {
        assert!(outcome.as_ref().is_err_and(|reason| reason.contains("another computer")), "{outcome:?}");
    }
}

#[test]
fn check_folder_when_no_solution_is_open_should_refuse_an_agent_only() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");

    // Act
    let [of_the_user, of_an_agent] = [CommandOrigin::User, AGENT].map(|origin| SearchAccess::new(files_of(origin), None).check_folder(folder.path()));

    // Assert
    assert_eq!(of_the_user, Ok(()));
    assert!(of_an_agent.is_err());
}

/// Covers FINDFILES-064: going to a result asks nothing of the disk, so what is not known is closed.
#[test]
fn check_for_when_nothing_was_looked_up_should_be_closed_to_agents_only() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let destination = PathDestination::of(root.path());
    let access = SearchAccess::new(files_of(CommandOrigin::User), Some(root.path().to_path_buf()));
    let check = |origin| access.check_for(&files_of(origin), root.path(), &destination).is_ok();

    // Act
    let before = (check(AGENT), check(CommandOrigin::User));
    access.prepare();
    let after = (check(AGENT), check(CommandOrigin::User));

    // Assert
    assert_eq!((before, after), ((false, true), (true, true)));
}
