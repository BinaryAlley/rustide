//! Unit tests for [`SearchAccess`].

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_platform::PathDestination;
use rustide_testkit::link_folder;
use rustide_user_interface::{AgentFolders, ClosedFolder, ClosedFolders, CommandDispatcher, FileAccess, FolderPlace};
use tempfile::TempDir;

use crate::search_access::SearchAccess;

/// An agent that was given the folder `Shop`.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(1)));

/// An agent that was given the folder `Shop2`.
const NEIGHBOR: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(2)));

/// An agent that was given nothing.
const NOBODY: CommandOrigin = CommandOrigin::Agent(None);

/// Two folders that are given to one agent each, and an application that knows whose they are.
struct TwoAgents {
    /// The application.
    context: TestAppContext,
    /// The folder around `Shop2` and `Shop`, which holds `Models`, `.git`, the closed folder `Choices`, and the links `Way` to `Shop2` and `Data` to `.git`.
    /// Every folder has a file `Cart.cs`.
    root: TempDir,
}

impl TwoAgents {
    /// Creates the folders and gives them to their agents.
    ///
    /// # Errors
    ///
    /// Returns why a folder could not be created.
    fn new() -> io::Result<Self> {
        let folders = Self { context: TestAppContext::single(), root: TempDir::new()? };
        for folder in ["Shop", "Shop/Models", "Shop/.git", "Shop/Choices", "Shop2"] {
            fs::create_dir_all(folders.path(folder))?;
            fs::write(folders.path(folder).join("Cart.cs"), "")?;
        }
        link_folder(&folders.path("Shop2"), &folders.path("Shop/Way"))?;
        link_folder(&folders.path("Shop/.git"), &folders.path("Shop/Data"))?;
        folders.give(AGENT, FolderPlace::new(folders.path("Shop")).follow());
        folders.give(NEIGHBOR, FolderPlace::new(folders.path("Shop2")).follow());
        let closed = ClosedFolder::new(folders.path("Shop/Choices"), "This did not run. The folder is closed.");
        folders.context.update(|app| ClosedFolders::close(app, closed));
        Ok(folders)
    }

    /// Gives `folder` to the agent `origin`.
    fn give(&self, origin: CommandOrigin, folder: FolderPlace) {
        if let CommandOrigin::Agent(Some(connection)) = origin {
            self.context.update(|app| AgentFolders::give(app, connection, vec![folder]));
        }
    }

    /// Returns the path of `name`, whose parts are separated by slashes.
    fn path(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.root.path().to_path_buf(), |path, part| path.join(part))
    }

    /// Returns what `origin` may use.
    fn files_of(&self, origin: CommandOrigin) -> FileAccess {
        self.context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| FileAccess::now(origin_app)))
    }

    /// Returns what a search that `origin` started may read, once it is in the background.
    fn search_of(&self, origin: CommandOrigin) -> SearchAccess {
        let access = SearchAccess::new(self.files_of(origin));
        access.prepare();
        access
    }
}

/// Covers FINDFILES-064, MCPOPTIONS-059, GITBASE-098 and MCPOPTIONS-054: what counts is where the path leads, and that is in a folder the agent was given.
#[test]
fn follow_when_an_agent_asks_should_allow_only_open_files_in_the_folder_it_was_given() {
    // Arrange
    let folders = TwoAgents::new().expect("the folders can be created");
    let cases = [
        ("a file in the folder", "Shop/Cart.cs", true),
        ("a file further down", "Shop/Models/Cart.cs", true),
        ("a neighbor whose name begins alike", "Shop2/Cart.cs", false),
        ("a way out", "Shop/../Shop2/Cart.cs", false),
        ("a link that leads out", "Shop/Way/Cart.cs", false),
        ("Git's own folder", "Shop/.git/Cart.cs", false),
        ("a link to Git's own folder", "Shop/Data/Cart.cs", false),
        ("a closed folder in the given one", "Shop/Choices/Cart.cs", false),
    ];
    let [access, of_nobody, of_the_user] = [AGENT, NOBODY, CommandOrigin::User].map(|origin| folders.search_of(origin));

    for (case, name, expected) in cases {
        let path = folders.path(name);

        // Act
        let followed = access.follow(&path);

        // Assert
        assert_eq!(followed.is_ok(), expected, "{case}: {followed:?}");
        assert_eq!(followed.ok().flatten(), expected.then(|| PathDestination::of(&path)), "{case}");
        assert!(of_nobody.follow(&path).is_err(), "{case}: an agent that was given nothing may read it");
        assert_eq!(of_the_user.follow(&path), Ok(None), "{case}");
    }
}

/// Covers MCPOPTIONS-059: the folders belong to one agent, so another one that is connected at the same time gets nothing from them.
#[test]
fn follow_when_two_agents_have_different_folders_should_allow_each_only_its_own() {
    // Arrange
    let folders = TwoAgents::new().expect("the folders can be created");
    let paths = ["Shop/Cart.cs", "Shop2/Cart.cs"].map(|name| folders.path(name));

    for (origin, expected) in [(AGENT, [true, false]), (NEIGHBOR, [false, true])] {
        let access = folders.search_of(origin);

        // Act
        let allowed = paths.each_ref().map(|path| access.follow(path).is_ok());

        // Assert
        assert_eq!(allowed, expected, "{origin:?}");
    }
}

/// Covers FINDFILES-018 and FINDFILES-064: a path on another computer is told by its name, before anything is asked there. Had somebody asked, the reason would
/// be that nobody knows where the path leads.
#[test]
fn follow_when_the_path_names_another_computer_should_refuse_an_agent_before_asking_there() {
    if !cfg!(windows) {
        return;
    }
    // Arrange
    let folders = TwoAgents::new().expect("the folders can be created");
    let access = folders.search_of(AGENT);
    let path = Path::new(r"\\127.0.0.1\no-such-share-of-rustide\Cart.cs");

    // Act
    let outcomes = [access.follow(path).map(drop), access.check_folder(path)];

    // Assert
    for outcome in outcomes {
        assert!(outcome.as_ref().is_err_and(|reason| reason.contains("outside the folders")), "{outcome:?}");
    }
}

/// Covers FINDFILES-064: whether an agent may look which files are in a folder is told from its name.
#[test]
fn check_folder_when_an_agent_asks_should_allow_only_open_folders_in_the_one_it_was_given() {
    // Arrange
    let folders = TwoAgents::new().expect("the folders can be created");
    let cases = [
        ("the folder", "Shop", true),
        ("a folder in it", "Shop/Models", true),
        ("the folder around it", "Shop/..", false),
        ("a neighbor whose name begins alike", "Shop2", false),
        ("a way out", "Shop/../Shop2", false),
        ("Git's own folder", "Shop/.git", false),
        ("a closed folder in the given one", "Shop/Choices", false),
    ];
    let [access, of_nobody, of_the_user] = [AGENT, NOBODY, CommandOrigin::User].map(|origin| SearchAccess::new(folders.files_of(origin)));

    for (case, name, expected) in cases {
        let path = folders.path(name);

        // Act
        let outcome = access.check_folder(&path);

        // Assert
        assert_eq!(outcome.is_ok(), expected, "{case}: {outcome:?}");
        assert!(of_nobody.check_folder(&path).is_err(), "{case}: an agent that was given nothing may look there");
        assert_eq!(of_the_user.check_folder(&path), Ok(()), "{case}");
    }
}

/// Covers FINDFILES-064: what a person's search found leads an agent only to files in its own folders.
#[test]
fn check_for_when_a_person_searched_should_be_closed_to_agents_outside_their_folders() {
    // Arrange
    let folders = TwoAgents::new().expect("the folders can be created");
    let cases = [
        ("Shop/Cart.cs", true),
        ("Shop2/Cart.cs", false),
        ("Shop/Way/Cart.cs", false),
        ("Shop/.git/Cart.cs", false),
        ("Shop/Data/Cart.cs", false),
        ("Shop/Choices/Cart.cs", false),
    ];

    for (name, expected) in cases {
        let path = folders.path(name);
        let destination = PathDestination::of(&path);

        // Act
        let [of_an_agent, of_nobody, of_the_user] =
            [AGENT, NOBODY, CommandOrigin::User].map(|origin| SearchAccess::check_for(&folders.files_of(origin), &path, &destination));

        // Assert
        assert_eq!(of_an_agent.is_ok(), expected, "{name}: {of_an_agent:?}");
        assert!(of_nobody.is_err(), "{name}: an agent that was given nothing may open it");
        assert_eq!(of_the_user, Ok(()), "{name}");
    }
}

/// Covers FINDFILES-064: going to a result asks nothing of the disk, so what is not known is closed. Here nobody has looked yet where the folder leads that the
/// agent was given.
#[test]
fn check_for_when_nothing_was_looked_up_should_be_closed_to_agents_only() {
    // Arrange
    let folders = TwoAgents::new().expect("the folders can be created");
    let (link, path) = (folders.path("Link"), folders.path("Link/Cart.cs"));
    link_folder(&folders.path("Shop"), &link).expect("the link can be created");
    let destination = PathDestination::of(&path);
    let [not_followed, followed] = [3, 4].map(|number| CommandOrigin::Agent(Some(AgentConnectionId::new(number))));
    folders.give(not_followed, FolderPlace::new(&link));
    folders.give(followed, FolderPlace::new(&link).follow());

    // Act
    let allowed = [not_followed, followed, CommandOrigin::User].map(|origin| SearchAccess::check_for(&folders.files_of(origin), &path, &destination).is_ok());

    // Assert
    assert_eq!(allowed, [false, true, true]);
}
