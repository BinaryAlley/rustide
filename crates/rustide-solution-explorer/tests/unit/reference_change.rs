//! Unit tests for [`ReferenceWork`] and [`circle_text`].

use std::{
    fs,
    path::{Path, PathBuf},
    slice,
    sync::{Arc, atomic::Ordering},
};

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_user_interface::{AgentFolders, FileAccess, FolderPlace, WaitingAccess, WorkInProgress};
use rustide_workspace::{SolutionFile, SolutionSaves, SolutionSession, fixtures::SampleSolutionFolder};

use super::{ReferenceChange, ReferenceWork, circle_text};
use crate::item_creation::{CreationEnd, CreationFailure};

/// What an agent is told about a file in none of its folders (MCPOPTIONS-059).
const OUTSIDE: &str = "This did not run. The file is outside the folders AI agents may use.";

/// Returns the work that adds references to `added` in the project "Sample.Library" of `folder`, for an agent that was given the folder `given`, or for the
/// user without one.
fn work(folder: &SampleSolutionFolder, added: &[PathBuf], given: Option<&Path>) -> ReferenceWork {
    let connection = AgentConnectionId::new(1);
    let access = TestAppContext::single().update(|app| match given {
        Some(place) => {
            AgentFolders::give(app, connection, vec![FolderPlace::new(place).follow()]);
            FileAccess::of(app, CommandOrigin::Agent(Some(connection)))
        }
        None => FileAccess::of(app, CommandOrigin::User),
    });
    let solution = SolutionFile::read(&folder.path("SampleSolution.slnx")).expect("the solution is valid");
    let project = folder.project_path("Sample.Library");
    ReferenceWork {
        change: ReferenceChange { project, added: added.to_vec(), removed: Vec::new(), is_from_dialog: false },
        session: SolutionSession::new(solution),
        access,
        waiting: TestAppContext::single().update(|app| WaitingAccess::follow(app).0),
        saves: SolutionSaves::default(),
        stop: Arc::default(),
        under_way: WorkInProgress::default(),
    }
}

/// Returns the reason why `end` is a failure, or an empty text.
fn reason(end: &CreationEnd) -> &str {
    match end {
        CreationEnd::Failed(CreationFailure { message, .. }) => message,
        CreationEnd::Succeeded | CreationEnd::Stopped => "",
    }
}

/// Covers REFS-007 and REFS-013: the file is written once, or not at all after a stop.
#[test]
fn run_when_it_was_stopped_should_leave_the_file_and_otherwise_write_it() {
    // Arrange
    let folder = SampleSolutionFolder::new(0).expect("the solution can be written");
    let path = folder.project_path("Sample.Library");
    let before = fs::read_to_string(&path).unwrap_or_default();
    let work = work(&folder, &[folder.project_path("Sample.Standard")], None);

    // Act
    work.stop.store(true, Ordering::Relaxed);
    let stopped = (work.run(), fs::read_to_string(&path).unwrap_or_default());
    work.stop.store(false, Ordering::Relaxed);
    let succeeded = work.run();

    // Assert
    assert_eq!(stopped, (CreationEnd::Stopped, before));
    assert_eq!(succeeded, CreationEnd::Succeeded);
    assert!(fs::read_to_string(&path).unwrap_or_default().contains("Sample.Standard.csproj"));
}

/// Covers REFS-052 and FILEOP-212: whatever checked it before, the work itself keeps an agent in its folders, for the project and for what is added.
#[test]
fn run_when_an_agent_may_not_use_a_project_should_refuse() {
    // Arrange
    let folder = SampleSolutionFolder::new(0).expect("the solution can be written");
    let elsewhere = tempfile::tempdir().expect("a temporary folder can be created");
    let outside = elsewhere.path().join("Outside.csproj");
    fs::write(&outside, "<Project />").expect("the file can be written");
    let path = folder.project_path("Sample.Library");
    let before = fs::read_to_string(&path).unwrap_or_default();
    let inside = path.parent().and_then(Path::parent).map_or_default(Path::to_path_buf);

    // Act
    let of_the_project = work(&folder, slice::from_ref(&outside), Some(elsewhere.path())).run();
    let of_the_added = work(&folder, &[outside], Some(&inside)).run();

    // Assert
    assert_eq!((reason(&of_the_project), reason(&of_the_added)), (OUTSIDE, OUTSIDE));
    assert_eq!(fs::read_to_string(&path).unwrap_or_default(), before);
}

/// Covers REFS-013: a project file that is gone is named with the reason.
#[test]
fn run_when_the_project_file_is_missing_should_say_so() {
    // Arrange
    let folder = SampleSolutionFolder::new(0).expect("the solution can be written");
    let work = work(&folder, &[folder.project_path("Sample.Standard")], None);
    fs::remove_file(folder.project_path("Sample.Library")).expect("the file can be removed");

    // Act
    let end = work.run();

    // Assert
    let message = reason(&end);
    assert!(message.starts_with("Sample.Library.csproj could not be changed: ") && message.ends_with('.'), "{message}");
}

/// Covers REFS-009 and REFS-052: the words for ways of every length, and for a project that may not be named.
#[test]
fn circle_text_when_the_way_gets_longer_should_name_every_project_on_it() {
    // Arrange
    let way = |names: &[&str]| names.iter().map(|name| Path::new("water").join(format!("{name}.csproj"))).collect::<Vec<PathBuf>>();
    let cases: [(&[&str], &str); 5] = [
        (&["Gate", "Core"], "Gate cannot be added, because it references Core itself."),
        (&["Gate", "Maps", "Core"], "Gate cannot be added, because it depends on Core through Maps."),
        (&["Gate", "Maps", "Tools", "Core"], "Gate cannot be added, because it depends on Core through Maps and Tools."),
        (&["Gate", "Maps", "Tools", "Bank", "Core"], "Gate cannot be added, because it depends on Core through Maps, Tools and Bank."),
        (&["Gate"], ""),
    ];

    for (names, text) in cases {
        // Act and assert
        assert_eq!(circle_text(&way(names), |_| true), text, "case: {names:?}");
    }
    let withheld = circle_text(&way(&["Gate", "Secret", "Core"]), |path| !path.ends_with("Secret.csproj"));
    assert_eq!(withheld, "Gate cannot be added, because it depends on Core through a project outside the folders AI agents may use.");
}
