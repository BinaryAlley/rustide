//! The [`DocumentOpenedNotification`] type.

/// Tells the host that the frontend opened a document, with its text: from now on the frontend owns the document's
/// text, and the host's language services use this text instead of the file's.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentOpenedNotification {
    /// The absolute path of the document's file.
    pub path: String,
    /// The version of the text.
    pub version: u64,
    /// The whole text.
    pub text: String,
}

#[cfg(test)]
#[path = "../tests/unit/document_opened_notification.rs"]
mod tests;
