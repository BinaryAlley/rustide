//! The [`SourceFilesChangedNotification`] type.

/// Tells the host that files were changed, made, replaced or deleted on the disk, once that is done, so that the language services go by the files as they are
/// now (DIAG-015 and DIAG-044 in specs/editor/diagnostics.md).
///
/// The host reads those that belong to a project of the open workspace anew when it needs them, and forgets what one that is gone declared. An open document
/// keeps the frontend's text. The host ignores every other path: one outside the workspace, a relative one, and one that cannot be a path. When it knows
/// something else then, it says so once with a [`crate::LanguageKnowledgeChangedNotification`]. The notification has no answer of its own.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourceFilesChangedNotification {
    /// The absolute paths of the files, each once, at most [`Self::MAXIMUM_PATH_COUNT`]. The host ignores a notification with more.
    pub paths: Vec<String>,
}

impl SourceFilesChangedNotification {
    /// How many paths one notification may have. The frontend sends more in several.
    pub const MAXIMUM_PATH_COUNT: usize = 1_000;
}

#[cfg(test)]
#[path = "../tests/unit/source_files_changed_notification.rs"]
mod tests;
