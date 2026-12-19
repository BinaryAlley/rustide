//! The [`ProjectModel`] trait.

use std::path::PathBuf;

use crate::ProjectChange;

/// What the kind of a project decides about operations on its files, so that the Solution Explorer knows nothing about MSBuild: the disk work, the questions
/// and the tree are the same for every kind (FILEOP-010, FILEOP-011). Every method answers at once, from what is known about the project.
///
/// [`LoadedProject`](crate::LoadedProject) implements it for .NET projects.
pub trait ProjectModel {
    /// Returns what adding `files` and the empty `folders` to the project needs, all given as absolute paths in the project's folder that need not exist. One
    /// item that cannot be added decides for all of them.
    fn change_for_adding(&self, files: &[PathBuf], folders: &[PathBuf]) -> ProjectChange;

    /// Returns the name with the number `number` that a new file gets before the user chose one, such as `Class1.cs` (FILEOP-022).
    fn first_file_name(&self, number: usize) -> String;
}

#[cfg(test)]
#[path = "../tests/unit/project_model.rs"]
mod tests;
