//! The [`PackageDependency`] type.

/// A dependency that a workspace crate declares in its manifest.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub(crate) struct PackageDependency {
    /// The name of the package depended on, even when the manifest renames it.
    name: String,
    /// The section that declares the dependency, or `None` for `[dependencies]`.
    kind: Option<DependencyKind>,
    /// Whether the dependency is optional, enabled only through a feature.
    #[serde(rename = "optional")]
    is_optional: bool,
}

impl PackageDependency {
    /// Returns the name of the package depended on.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// Returns whether the dependency is declared in `[dev-dependencies]`.
    pub(crate) fn is_development(&self) -> bool {
        self.kind == Some(DependencyKind::Development)
    }

    /// Returns whether the dependency is optional, enabled only through a feature.
    pub(crate) const fn is_optional(&self) -> bool {
        self.is_optional
    }
}

/// The manifest section that declares a dependency, other than `[dependencies]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
enum DependencyKind {
    /// `[dev-dependencies]`.
    #[serde(rename = "dev")]
    Development,
    /// `[build-dependencies]`.
    #[serde(rename = "build")]
    Build,
}

#[cfg(test)]
#[path = "../tests/unit/package_dependency.rs"]
mod tests;
