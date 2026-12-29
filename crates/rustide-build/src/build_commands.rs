//! The commands that build.

use rustide_commands::{CommandId, CommandParameter, ParameterKind};

/// Builds the solution: Build > Build Solution (BUILD-001).
pub(crate) const BUILD_SOLUTION: CommandId = CommandId::new("build.build-solution");

/// Builds the solution from scratch: Build > Rebuild Solution (BUILD-013).
pub(crate) const REBUILD_SOLUTION: CommandId = CommandId::new("build.rebuild-solution");

/// Deletes what earlier builds of the solution produced: Build > Clean Solution (BUILD-014).
pub(crate) const CLEAN_SOLUTION: CommandId = CommandId::new("build.clean-solution");

/// Builds projects with those they need: Build > Build Shop.Core (BUILD-015).
pub(crate) const BUILD_PROJECT: CommandId = CommandId::new("build.build-project");

/// Builds projects from scratch: Build > Rebuild Shop.Core (BUILD-015).
pub(crate) const REBUILD_PROJECT: CommandId = CommandId::new("build.rebuild-project");

/// Deletes what earlier builds of projects produced: Build > Clean Shop.Core (BUILD-015).
pub(crate) const CLEAN_PROJECT: CommandId = CommandId::new("build.clean-project");

/// Builds projects and makes their NuGet packages: Build > Pack Shop.Core (BUILD-019).
pub(crate) const PACK: CommandId = CommandId::new("build.pack");

/// Stops the running build: Build > Cancel (BUILD-040).
pub(crate) const CANCEL: CommandId = CommandId::new("build.cancel");

/// The argument that names projects.
pub(crate) const PROJECTS_ARGUMENT: &str = "projects";

/// The parameter of the commands that act on projects (BUILD-072).
pub(crate) const PROJECTS_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: PROJECTS_ARGUMENT,
    description: "The projects: the full paths of their project files, or their names, separated by semicolons, where one with a semicolon in it stands in double quotes. When left out, the project of the item selected in Solution Explorer or of the active document, whichever was used last.",
    kind: ParameterKind::Text,
    is_required: false,
}];
