//! The [`FixAllScope`] type.

/// Where a fix can be applied to everything that is the same (QUICKACT-013).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FixAllScope {
    /// In the document.
    Document,
    /// In the project of the document.
    Project,
    /// In the solution.
    Solution,
    /// In the member that the place is in.
    ContainingMember,
    /// In the type that the place is in.
    ContainingType,
}
