//! The [`DocumentClosedNotification`] type.

/// Tells the host that the frontend closed a document: its language services use the file's text again.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentClosedNotification {
    /// The absolute path of the document's file.
    pub path: String,
}

#[cfg(test)]
#[path = "../tests/unit/document_closed_notification.rs"]
mod tests;
