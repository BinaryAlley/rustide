//! The [`NewFilePlace`] type.

/// Where a new file is made, as far as its language needs to know to write what is in it (FILEOP-026).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewFilePlace {
    /// The file's name with its extension, if it has one.
    pub file_name: String,
    /// The names of the folders between the project's own one and the file, from the outermost to the innermost one.
    pub folders: Vec<String>,
    /// The namespace that the types of the project's own folder belong to, if the project has one.
    pub root_namespace: Option<String>,
    /// The version of the project's language, as the project or its SDK names it, such as `14.0` or `latest`; `None` when nothing names one.
    pub language_version: Option<String>,
}
