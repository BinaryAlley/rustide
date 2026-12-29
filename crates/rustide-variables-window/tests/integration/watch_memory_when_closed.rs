//! Integration tests for the watches of a solution that closes soon after it was opened (VARIABLES-090, VARIABLES-129).

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, SolutionState};
use rustide_workspace::{RememberedWatches, fixtures::SolutionOnDisk};

use crate::watch_shell::WatchShell;

/// Covers VARIABLES-090 and VARIABLES-129: a watch that is added while the stored ones are still being read is kept with the solution. When the solution closes
/// before they are read, it is lost.
#[test]
fn close_when_the_stored_watches_are_still_read_should_keep_what_was_added() {
    // Arrange
    let files = SolutionOnDisk::new();
    let stored = RememberedWatches { windows: [vec!["stored".to_owned()], Vec::new(), Vec::new(), Vec::new()] };
    stored.write(&files.state_folder()).expect("it can be written");
    let watched = WatchShell::new().expect("the shell can be set up");
    watched.shell.context.update(|app| SolutionState::start(app, Some(files.key_folder())));
    watched.shell.begin_opening(&files);
    while !watched.shell.context.update(|app| SolutionState::folder(app).is_some()) {
        assert!(watched.shell.context.executor().tick(), "the solution opens");
    }

    // Act
    let arguments = CommandArguments::default().with("expression", "added").with("window", "watch-1");
    let added = watched.shell.context.update(|app| CommandDispatcher::run(CommandId::new("watch.add"), &arguments, app));
    let while_read = watched.names();
    watched.shell.close_solution();

    // Assert
    let remembered = RememberedWatches::read(&files.state_folder()).unwrap_or_default().windows;
    assert_eq!((added, while_read), (CommandOutcome::Completed, vec!["added".to_owned()]), "the stored ones are not read yet");
    assert_eq!(remembered[0], ["stored", "added"]);
}
