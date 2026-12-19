//! The [`SourceFilesAddedNotification`] type.

/// Tells the host that the frontend created source files that a project of the open workspace compiles, before it opens them: the language services count them
/// to the project at once, without evaluating it again. The host ignores a project that is not part of the workspace and a file that the project has already.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourceFilesAddedNotification {
    /// The absolute path of the project file.
    pub project_path: String,
    /// The absolute paths of the files.
    pub paths: Vec<String>,
}

#[cfg(test)]
#[path = "../tests/unit/source_files_added_notification.rs"]
mod tests;
