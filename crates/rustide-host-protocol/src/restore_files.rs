//! The [`RestoreFiles`] type.

/// What a restore of one project's packages reads and where it writes to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RestoreFiles {
    /// The absolute path of the folder that the restore writes its results to, usually `obj` in the project's folder.
    pub folder: String,
    /// The absolute paths of the files that decide which packages the project needs and where they come from: the project file, the files it imports, and the
    /// configuration files of NuGet that are there. Those of the .NET SDK, of packages and in `folder` are not among them.
    pub inputs: Vec<String>,
}

#[cfg(test)]
#[path = "../tests/unit/restore_files.rs"]
mod tests;
