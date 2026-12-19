//! Unit tests for [`AgentFolders`] and [`UsableFolders`].

use std::path::PathBuf;

use gpui::TestAppContext;
use rustide_commands::AgentConnectionId;

use crate::{AgentFolders, FolderPlace, agent_folders::UsableFolders};

/// Returns the names of the folders that the agent of `connection` may use.
fn names_of(context: &TestAppContext, connection: Option<AgentConnectionId>) -> Vec<PathBuf> {
    context.read(|app| AgentFolders::of(app, connection).iter().map(|folder| folder.path().to_path_buf()).collect())
}

/// Covers MCPOPTIONS-059: the folders belong to one connection, and nothing that is sent later changes them.
#[test]
fn give_when_a_connection_has_folders_should_keep_them_for_it_alone() {
    // Arrange
    let context = TestAppContext::single();
    let [with_folders, without_folders] = [1, 2].map(AgentConnectionId::new);

    // Act
    context.update(|app| AgentFolders::give(app, with_folders, vec![FolderPlace::new("first")]));
    context.update(|app| AgentFolders::give(app, with_folders, vec![FolderPlace::new("second")]));

    // Assert
    assert_eq!(names_of(&context, Some(with_folders)), [PathBuf::from("first")]);
    assert_eq!(names_of(&context, Some(without_folders)), Vec::<PathBuf>::new());
    assert_eq!(names_of(&context, None), Vec::<PathBuf>::new());
}

/// Covers MCPOPTIONS-059, "belong to its connection": they end with it, and only with it.
#[test]
fn take_back_when_a_connection_has_ended_should_leave_the_others_theirs() {
    // Arrange
    let context = TestAppContext::single();
    let [ended, other] = [1, 2].map(AgentConnectionId::new);
    for connection in [ended, other] {
        context.update(|app| AgentFolders::give(app, connection, vec![FolderPlace::new("given")]));
    }

    // Act
    context.update(|app| AgentFolders::take_back(app, ended));

    // Assert
    assert_eq!(names_of(&context, Some(ended)), Vec::<PathBuf>::new());
    assert_eq!(names_of(&context, Some(other)), [PathBuf::from("given")]);
}

#[test]
fn of_when_nothing_was_ever_said_should_be_no_folder() {
    // Act and Assert
    assert_eq!(names_of(&TestAppContext::single(), Some(AgentConnectionId::new(1))), Vec::<PathBuf>::new());
}

/// Covers MCPOPTIONS-059, "whichever is open at that moment".
#[test]
fn set_solution_when_it_changes_should_give_every_agent_the_folder_of_the_last_one() {
    // Arrange
    let context = TestAppContext::single();
    let connection = AgentConnectionId::new(1);
    context.update(|app| AgentFolders::give(app, connection, vec![FolderPlace::new("given")]));
    context.update(|app| AgentFolders::set_solution(app, Some(FolderPlace::new("first"))));

    // Act
    context.update(|app| AgentFolders::set_solution(app, Some(FolderPlace::new("second"))));
    let names = [None, Some(connection)].map(|asking| names_of(&context, asking));
    context.update(|app| AgentFolders::set_solution(app, None));
    let names_without_solution = [None, Some(connection)].map(|asking| names_of(&context, asking));

    // Assert
    assert_eq!(names, [vec![PathBuf::from("second")], vec![PathBuf::from("given"), PathBuf::from("second")]]);
    assert_eq!(names_without_solution, [vec![], vec![PathBuf::from("given")]]);
}

/// Covers MCPOPTIONS-059 for a solution that did not come from the disk: its folder is followed when it is needed, and no other one again.
#[test]
fn follow_when_a_place_is_not_known_should_find_only_the_one_of_the_solution() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let place = FolderPlace::new(folder.path());
    let usable = UsableFolders { given: [place.clone()].into(), solution: Some(place.clone().into()) };

    // Act
    let followed = usable.follow();
    let again = followed.follow();

    // Assert
    assert_eq!(followed.iter().collect::<Vec<_>>(), [&place, &place.clone().follow()]);
    assert_eq!(again.iter().collect::<Vec<_>>(), followed.iter().collect::<Vec<_>>());
}
