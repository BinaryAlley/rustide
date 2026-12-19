//! The commands that build.

use rustide_commands::CommandId;

/// Builds the solution: Build > Build Solution (BUILD-001).
pub(crate) const BUILD_SOLUTION: CommandId = CommandId::new("build.build-solution");

/// Stops the running build: Build > Cancel (BUILD-040).
pub(crate) const CANCEL: CommandId = CommandId::new("build.cancel");
