//! The [`PackageIdentity`] type.

/// One version of a package.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageIdentity {
    /// The name of the package. Two names that differ only in the case of their letters are the same.
    pub name: String,
    /// The version, such as `13.0.3` or `2.0.0-beta.1`, as NuGet writes it in full.
    pub version: String,
}

#[cfg(test)]
#[path = "../tests/unit/package_identity.rs"]
mod tests;
