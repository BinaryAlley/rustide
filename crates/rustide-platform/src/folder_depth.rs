//! The [`FolderDepth`] type.

/// How deep a [`FolderWatch`](crate::FolderWatch) follows a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderDepth {
    /// Only what lies directly in the folder.
    FolderOnly,
    /// Everything in the folder and in its subfolders, also in those that appear later. What lies behind a link in the folder is not followed.
    WithSubfolders,
}
