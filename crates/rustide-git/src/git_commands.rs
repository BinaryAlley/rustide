//! The commands of Git.

use rustide_commands::CommandId;

/// Reads the whole state of the repository again (GITBASE-014).
pub(crate) const REFRESH: CommandId = CommandId::new("git.refresh");
