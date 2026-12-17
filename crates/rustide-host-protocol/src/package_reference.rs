//! The [`PackageReference`] type.

/// A NuGet package a project references.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageReference {
    /// The package identifier.
    pub name: String,
    /// The version or version range the project asks for, or `None` when it names none, as with central package
    /// management.
    pub version: Option<String>,
}

#[cfg(test)]
#[path = "../tests/unit/package_reference.rs"]
mod tests;
