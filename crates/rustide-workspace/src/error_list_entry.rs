//! The [`ErrorListEntry`] type.

use crate::{EntryPlace, EntryProject, Severity};

/// An error, a warning or a message as it is added to the Error List.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorListEntry {
    /// How serious it is.
    pub severity: Severity,
    /// Its code, such as `CS0103`.
    pub code: Option<String>,
    /// What it says. The text may have several lines.
    pub description: String,
    /// The project it belongs to.
    pub project: Option<EntryProject>,
    /// The place it points to.
    pub place: Option<EntryPlace>,
    /// The program or task it comes from.
    pub tool: Option<String>,
    /// The address of its documentation. Whoever made the message chose it, so it can be anything.
    pub help_address: Option<String>,
}
