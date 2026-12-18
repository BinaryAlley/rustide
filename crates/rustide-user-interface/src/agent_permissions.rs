//! The permissions that commands of several features need when an AI agent runs them (ADR 0006, MCPOPTIONS-022). A feature with a danger of its own adds its
//! permission itself, with [`CommandDispatcher::add_permission`].

use gpui::App;
use rustide_commands::{AgentPermission, CommandError};

use crate::CommandDispatcher;

/// Throwing away work that is not saved or not committed.
pub const DISCARD_UNSAVED_WORK: AgentPermission = AgentPermission {
    name: "Discard Unsaved Work",
    description: "Agents may throw away work that is not saved or not committed: close documents without saving them, undo changes to files, delete stashes, and clear text such as the build output. Nothing brings it back.",
};

/// Closing the program the user works in.
pub const EXIT_RUSTIDE: AgentPermission = AgentPermission {
    name: "Exit Rustide",
    description: "Agents may close Rustide while you are working in it. This also stops what is still running, such as a build.",
};

/// Deleting and replacing files.
pub const DELETE_FILES: AgentPermission = AgentPermission {
    name: "Delete Files",
    description: "Agents may delete files and folders, replace a file with another one, and remove projects and build configurations. Rustide cannot bring them back.",
};

/// Opening a solution, project, folder or workspace, which can run commands that it names, and closing one, which an agent could not open again.
pub const OPEN_SOLUTIONS: AgentPermission = AgentPermission {
    name: "Open Solutions",
    description: "Agents may open and close solutions, projects and folders, also ones you have never seen. A solution decides what runs on this computer when it is opened, built or started. Switch this on only if you trust the folders your agents may use.",
};

/// Starting programs, which includes building and testing.
pub const RUN_PROGRAMS: AgentPermission = AgentPermission {
    name: "Run Programs",
    description: "Agents may build, run, test and debug, install packages, open a terminal and open web addresses. A program can do everything you can do on this computer, even what the other switches on this page forbid. Switch this on only if you trust the agent and the solution.",
};

/// Sending something to a server.
pub const PUSH: AgentPermission = AgentPermission {
    name: "Push",
    description: "Agents may send commits, branches and tags to a server, and replace or delete what is there. Other people can see it at once, and you may not be able to take it back.",
};

/// Adds the permissions of this file to the one list.
///
/// # Errors
///
/// Returns [`CommandError::DuplicatePermission`] when one of them is in the list already.
pub(crate) fn add_agent_permissions(app: &mut App) -> Result<(), CommandError> {
    [DISCARD_UNSAVED_WORK, EXIT_RUSTIDE, DELETE_FILES, OPEN_SOLUTIONS, RUN_PROGRAMS, PUSH]
        .into_iter()
        .try_for_each(|permission| CommandDispatcher::add_permission(app, permission))
}
