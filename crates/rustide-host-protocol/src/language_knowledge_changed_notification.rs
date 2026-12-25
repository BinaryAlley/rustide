//! The [`LanguageKnowledgeChangedNotification`] type.

/// Tells the frontend that the host's language services know more or something else than before, so what they answered until now may be different when it is
/// asked for again (SYNTAX-083 in specs/editor/syntax-coloring.md).
///
/// The host sends it after a solution was loaded or closed, projects were loaded again, source files were added, the file of a closed document turned out to
/// have another text (DIAG-008) or files of the solution were changed on the disk (DIAG-015), once every open document is where it belongs now, and never
/// before. So whatever is asked after it was read is answered from the new knowledge. It follows no load that failed or was cancelled.
#[expect(
    clippy::empty_structs_with_brackets,
    reason = "a struct with braces serializes as the empty object `{}` the body must be; a unit struct would be `null`"
)]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LanguageKnowledgeChangedNotification {}

#[cfg(test)]
#[path = "../tests/unit/language_knowledge_changed_notification.rs"]
mod tests;
