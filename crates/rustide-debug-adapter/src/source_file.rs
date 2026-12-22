//! The [`SourceFile`] type.

/// A file of source code, as the debugger and Rustide name it to each other.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceFile {
    /// The file's name without its folder.
    pub name: String,
    /// The file's path, in the operating system's form.
    pub path: String,
}

#[cfg(test)]
#[path = "../tests/unit/source_file.rs"]
mod tests;
