//! The [`RestoreFiles`] type.

use std::path::Path;

/// What a restore of one project's packages reads and where it writes to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RestoreFiles {
    /// The absolute path of the folder that the restore writes its results to, usually `obj` in the project's folder.
    pub folder: String,
    /// The absolute paths of the files that decide which packages the project needs and where they come from: the project file, the files it imports, and the
    /// configuration files of NuGet that are there. Those of the .NET SDK, of packages and in `folder` are not among them. They are at most
    /// [`Self::MAXIMUM_INPUT_COUNT`]; of a project with more the host names none, which says that they are not known.
    pub inputs: Vec<String>,
    /// The absolute path of the file that has the versions of the packages for several projects, or `None`, which is not written, when the project has them itself
    /// (NUGET-057).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub central_versions_file: Option<String>,
}

impl RestoreFiles {
    /// How many files may decide about the packages of one project.
    pub const MAXIMUM_INPUT_COUNT: usize = 10_000;

    /// Returns whether the files can be what they say: there are inputs, not too many, and every path is absolute. The host is a process of its own that reads
    /// what projects say, so the frontend asks this before it looks at a file. Without it, it does not know whether the packages are there.
    pub fn is_plausible(&self) -> bool {
        (1..=Self::MAXIMUM_INPUT_COUNT).contains(&self.inputs.len())
            && self.inputs.iter().chain([&self.folder]).chain(&self.central_versions_file).all(|path| Path::new(path).is_absolute())
    }
}

#[cfg(test)]
#[path = "../tests/unit/restore_files.rs"]
mod tests;
