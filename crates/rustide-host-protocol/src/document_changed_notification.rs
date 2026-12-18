//! The [`DocumentChangedNotification`] type.

use crate::DocumentChange;

/// Tells the host how an open document's text changed to make a new version.
///
/// The changes turn the previous version the host was sent into `version`; their ranges refer to that previous text,
/// are in order and do not overlap.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentChangedNotification {
    /// The absolute path of the document's file.
    pub path: String,
    /// The version the changes make.
    pub version: u64,
    /// The changes, in order.
    pub changes: Vec<DocumentChange>,
}

#[cfg(test)]
#[path = "../tests/unit/document_changed_notification.rs"]
mod tests;
