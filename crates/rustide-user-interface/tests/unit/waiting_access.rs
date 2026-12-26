//! Unit tests for [`WaitingAccess`].

use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use gpui::{App, Subscription, TestAppContext};
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_platform::PathDestination;
use rustide_testkit::link_folder;
use tempfile::TempDir;

use crate::{
    AgentConnections, AgentFolders, ClosedFolder, ClosedFolders, CommandDispatcher, DELETE_FILES, FolderPlace, WaitingAccess,
    agent_permissions::register_agent_permissions,
    file_access::OUTSIDE_REFUSAL,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
};

/// The connection of the agent.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(1);

/// What the agent is told when MCP is off.
const SWITCHED_OFF: &str = "This did not run. MCP was switched off meanwhile.";

/// What the agent is told about the folder that is closed.
const CLOSED: &str = "This did not run. The folder is closed.";

/// An application with MCP and Delete Files on, and two folders.
struct WaitingShell {
    /// The application.
    context: TestAppContext,
    /// The folder that the agent was given.
    given: TempDir,
    /// The folder of the solution.
    solution: TempDir,
}

impl WaitingShell {
    /// Sets it up.
    ///
    /// # Errors
    ///
    /// Returns why a folder could not be made, or a permission not registered.
    fn new() -> Result<Self, Box<dyn Error>> {
        let shell = Self { context: TestAppContext::single(), given: tempfile::tempdir()?, solution: tempfile::tempdir()? };
        fs::create_dir_all(shell.given.path().join("sub"))?;
        shell.context.update(register_agent_permissions)?;
        shell.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &[DELETE_FILES.name]);
            AgentConnections::connect(app, CONNECTION);
            AgentFolders::give(app, CONNECTION, vec![FolderPlace::new(shell.given.path()).follow()]);
            AgentFolders::set_solution(app, Some(FolderPlace::new(shell.solution.path()).follow()));
        });
        Ok(shell)
    }

    /// Begins something for `origin`.
    fn follow(&self, origin: CommandOrigin) -> (WaitingAccess, Vec<Subscription>) {
        self.context.update(|app| CommandDispatcher::run_for(app, origin, WaitingAccess::follow))
    }
}

/// Returns where `path` leads.
fn place_of(path: &Path) -> PathBuf {
    PathDestination::of(path).path().map_or_default(Path::to_path_buf)
}

/// Covers FILECMD-052 and MCPOPTIONS-043: what holds at the end is what counts, for the first look and the last one, and it is taken back when it changes
/// back. Replacing needs Delete Files beside it, and nothing else does.
#[test]
fn check_place_when_something_changed_since_should_say_what_holds_now() {
    let no_change: fn(&mut App) = |_| {};
    let delete_off: fn(&mut App) = |app| switch_agent_permissions_off(app, &[DELETE_FILES.name]);
    let everything_off: fn(&mut App) = |app| switch_mcp(app, false);
    let off_and_on: fn(&mut App) = |app| {
        switch_mcp(app, false);
        switch_mcp(app, true);
    };
    let another_solution: fn(&mut App) = |app| AgentFolders::set_solution(app, None);
    let connection_ends: fn(&mut App) = |app| AgentConnections::end(app, CONNECTION);
    for (case, change, new_given, replaced_given, new_solution) in [
        ("nothing", no_change, None, None, None),
        ("Delete Files is off", delete_off, None, Some(DELETE_FILES.name), None),
        ("MCP is off", everything_off, Some(SWITCHED_OFF), Some(SWITCHED_OFF), Some(SWITCHED_OFF)),
        ("MCP is on again", off_and_on, None, None, None),
        ("the solution closes", another_solution, None, None, Some(OUTSIDE_REFUSAL)),
        ("the connection ends", connection_ends, None, None, None),
    ] {
        // Arrange
        let shell = WaitingShell::new().expect("the folders can be made");
        let [in_given, in_solution] = [&shell.given, &shell.solution].map(|folder| place_of(&folder.path().join("new.txt")));
        let (access, _following) = shell.follow(CommandOrigin::Agent(Some(CONNECTION)));

        // Act
        shell.context.update(change);

        // Assert
        let answers = [access.check_place(&in_given, false), access.check_place(&in_given, true), access.check_place(&in_solution, false)];
        for (answer, expected) in answers.iter().zip([new_given, replaced_given, new_solution]) {
            let is_as_expected = match (answer, expected) {
                (Ok(()), None) => true,
                (Err(told), Some(reason)) => told.contains(reason),
                (Ok(()), Some(_)) | (Err(_), None) => false,
            };
            assert!(is_as_expected, "{case}: {answers:?}");
        }
        assert_eq!(access.place_to_write(&in_given).map(drop).err().as_deref(), new_given, "{case}");
        assert_eq!(access.files().check(&in_solution, None).err(), new_solution.filter(|reason| *reason == OUTSIDE_REFUSAL).map(str::to_owned), "{case}");
    }
}

/// Covers FILECMD-052: a folder that leads elsewhere by the end, and one that was closed to agents meanwhile, take nothing.
#[test]
fn check_place_when_the_folder_is_not_the_same_should_refuse_it() {
    // Arrange
    let shell = WaitingShell::new().expect("the folders can be made");
    let elsewhere = tempfile::tempdir().expect("a folder can be made");
    let sub = shell.given.path().join("sub");
    let place = place_of(&sub.join("new.txt"));
    let (access, _following) = shell.follow(CommandOrigin::Agent(Some(CONNECTION)));
    let before = access.check_place(&place, false);

    // Act
    fs::remove_dir(&sub).expect("the folder is empty");
    link_folder(elsewhere.path(), &sub).expect("the folder can be linked");
    let outside = access.check_place(&place, false);
    fs::remove_dir(&sub).or_else(|_| fs::remove_file(&sub)).expect("the link can be deleted");
    link_folder(shell.solution.path(), &sub).expect("the folder can be linked");
    let to_another_folder = access.check_place(&place, false);
    shell.context.update(|app| ClosedFolders::close(app, ClosedFolder::new(shell.given.path(), CLOSED)));
    let closed = access.check_place(&place, false);

    // Assert
    assert_eq!(before, Ok(()));
    assert_eq!([outside, to_another_folder], [(); 2].map(|()| Err(OUTSIDE_REFUSAL.to_owned())));
    assert_eq!(closed, Err(CLOSED.to_owned()));
}

/// Covers MCPOPTIONS-055: people and Rustide are refused nothing, whatever is switched off, and write to the name that they gave.
#[test]
fn check_place_when_no_agent_is_behind_it_should_refuse_nothing() {
    for origin in [CommandOrigin::User, CommandOrigin::Rustide] {
        // Arrange
        let shell = WaitingShell::new().expect("the folders can be made");
        let path = env::temp_dir().join("elsewhere").join("new.txt");
        let (access, following) = shell.follow(origin);

        // Act
        shell.context.update(|app| switch_mcp(app, false));

        // Assert
        assert_eq!([false, true].map(|is_replacing| access.check_place(&path, is_replacing)), [Ok(()), Ok(())], "{origin:?}");
        assert_eq!(access.place_to_write(&path), Ok(path), "{origin:?}");
        assert!(following.is_empty() && access.files().is_unrestricted(), "{origin:?}");
    }
}

/// Covers MCPOPTIONS-041 and MCPOPTIONS-043: work that needs a permission from its beginning to its end stops once that is off, which is said by its name, and
/// goes on when it is on again. A person needs none.
#[test]
fn follow_with_when_the_permission_is_switched_off_should_let_nothing_be_written() {
    for (origin, is_agent) in [(CommandOrigin::Agent(Some(CONNECTION)), true), (CommandOrigin::User, false)] {
        // Arrange
        let shell = WaitingShell::new().expect("the folders can be made");
        let place = place_of(&shell.given.path().join("new.txt"));
        let start = |app: &mut App| WaitingAccess::follow_with(app, &[&DELETE_FILES]);
        let (access, _following) = shell.context.update(|app| CommandDispatcher::run_for(app, origin, start));
        let answers = || [access.place_to_write(&place).map(drop), access.check_place(&place, false)];
        let before = answers();

        // Act
        shell.context.update(|app| switch_agent_permissions_off(app, &[DELETE_FILES.name]));
        let while_off = answers();
        shell.context.update(|app| switch_agent_permissions_on(app, &[DELETE_FILES.name]));

        // Assert
        let is_refused = while_off.iter().all(|answer| answer.as_ref().is_err_and(|reason| reason.contains(DELETE_FILES.name)));
        assert_eq!(is_refused, is_agent, "{origin:?}: {while_off:?}");
        assert_eq!((before, answers()), ([Ok(()), Ok(())], [Ok(()), Ok(())]), "{origin:?}");
    }
}
