//! The [`ServerCommit`] type.

/// A commit that a branch on a server has and the checked-out branch does not (GITREMOTE-044).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerCommit {
    /// The commit's short id, such as `1a2b3c4d`.
    pub short_id: String,
    /// The first line of the commit's message.
    pub summary: String,
    /// The commit's author, with the e-mail address, such as `Ada Example <ada@example.invalid>`.
    pub author: String,
}
