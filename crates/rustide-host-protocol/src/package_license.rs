//! The [`PackageLicense`] type.

/// How a package says under which license it is.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum PackageLicense {
    /// By the short names of licenses, such as `MIT OR Apache-2.0`.
    Expression {
        /// The expression.
        expression: String,
        /// The address of a page with its text.
        address: Option<String>,
    },
    /// By a text in the package, which a [`crate::ReadPackageTextRequest`] reads.
    File {
        /// The address of a page of the source with this text.
        address: Option<String>,
    },
    /// By an address alone, as old packages do.
    Address {
        /// The address, which the author chose.
        address: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/package_license.rs"]
mod tests;
