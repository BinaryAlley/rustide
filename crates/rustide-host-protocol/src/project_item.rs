//! The [`ProjectItem`] type.

/// A file or folder that a project includes, as MSBuild evaluated it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectItem {
    /// The MSBuild item type, such as `Compile`, `None`, `Content`, `EmbeddedResource` or `Folder`.
    pub item_type: String,
    /// The absolute path of the file or folder.
    pub path: String,
    /// Where the item appears in the project when that differs from its location on disk: the `Link` metadata, a
    /// path relative to the project folder.
    pub link: Option<String>,
    /// The file this item belongs under: the `DependentUpon` metadata, as written in the project.
    pub dependent_upon: Option<String>,
}

#[cfg(test)]
#[path = "../tests/unit/project_item.rs"]
mod tests;
