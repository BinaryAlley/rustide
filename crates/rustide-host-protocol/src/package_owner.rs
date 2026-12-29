//! The [`PackageOwner`] type.

/// Who a package belongs to at its source.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageOwner {
    /// The name.
    pub name: String,
    /// The address of the owner's page at the source, or `None` when the source has none.
    pub address: Option<String>,
}

#[cfg(test)]
#[path = "../tests/unit/package_owner.rs"]
mod tests;
