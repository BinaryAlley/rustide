//! Unit tests for [`AgentReach`] (GITBASE-101, "What the agent may change", and GITBASE-103).

use std::{fs, path::Path};

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_platform::PathDestination;
use rustide_testkit::link_folder;
use rustide_user_interface::{AgentFolders, FileAccess, FolderPlace};
use tempfile::TempDir;

use crate::agent_reach::AgentReach;

/// Returns a folder with the work tree `Shop` and beside it the folders `given`, the agent's, and `beside`, and the links `Shop/out` to `beside` and `way` to
/// `Shop`.
fn folders() -> TempDir {
    let root = tempfile::tempdir().expect("a temporary folder is made");
    for name in ["Shop/.git/hooks", "Shop/tools", "given", "beside"] {
        fs::create_dir_all(root.path().join(name)).expect("the folder can be made");
    }
    link_folder(&root.path().join("beside"), &root.path().join("Shop").join("out")).expect("the link can be made");
    link_folder(&root.path().join("Shop"), &root.path().join("way")).expect("the link can be made");
    root
}

/// Returns what an agent may change around the work tree `Shop` of `root` that was given the folder `given`.
fn reach(root: &Path) -> AgentReach {
    let context = TestAppContext::single();
    let connection = AgentConnectionId::new(1);
    let access = context.update(|app| {
        AgentFolders::give(app, connection, vec![FolderPlace::new(root.join("given"))]);
        FileAccess::of(app, CommandOrigin::Agent(Some(connection)))
    });
    AgentReach::of(&root.join("Shop"), &access).expect("the folder is there")
}

/// Covers names and what they lead to: a link among the agent's files counts by its name, one beside them by what it leads to.
#[test]
fn may_change_named_when_paths_lead_to_different_places_should_count_the_work_tree_and_the_given_folder() {
    // Arrange
    let root = folders();
    let reach = reach(root.path());
    let cases = [
        ("Shop/tools", true),
        ("Shop/later/x", true),
        ("Shop/.git/hooks/x", false),
        ("Shop/.git/../tools", true),
        ("Shop/out/x", true),
        ("given/x", true),
        ("way/tools", true),
        ("way/.git/hooks", false),
        ("beside/x", false),
    ];
    for (name, expected) in cases {
        // Act
        let may_change = reach.may_change_named(&root.path().join(name));

        // Assert
        assert_eq!(may_change, expected, "case: {name}");
    }
}

/// Covers the question about a place that was followed, for which the name of a link no longer counts.
#[test]
fn may_change_when_a_link_leads_out_should_go_by_the_place() {
    // Arrange
    let root = folders();
    let reach = reach(root.path());

    // Act
    let answers = ["Shop/out", "way/tools"].map(|name| reach.may_change(&PathDestination::of(&root.path().join(name))));

    // Assert
    assert_eq!(answers, [false, true]);
    assert_eq!(reach.top_folder(), root.path().join("Shop"));
}

/// Covers GITBASE-103: beside the work tree the folders count that some agent could use, also when the work tree is one of them, and everything when nobody
/// knows which those were. Git's own data folder never does.
#[test]
fn of_folders_when_the_folders_are_known_or_not_should_count_them_or_everything() {
    // Arrange
    let root = folders();
    let names = ["Shop/tools", "Shop/.git/hooks/x", "given/x", "beside/x"];

    // Act
    let answers = [Some(vec![root.path().join("given"), root.path().join("Shop")]), Some(Vec::new()), None].map(|given| {
        let reach = AgentReach::of_folders(&root.path().join("Shop"), given).expect("the folder is there");
        names.map(|name| reach.may_change_named(&root.path().join(name)))
    });

    // Assert
    assert_eq!(answers, [[true, false, true, false], [true, false, false, false], [true, false, true, true]]);
}
