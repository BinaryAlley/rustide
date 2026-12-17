//! The [`WorkspacePackage`] type.

use std::collections::BTreeMap;

use crate::PackageDependency;

/// A crate of the workspace, with the dependencies and features its manifest declares.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub(crate) struct WorkspacePackage {
    /// The package name.
    name: String,
    /// The identifier `cargo metadata` gives the package, which its list of workspace members refers to.
    id: String,
    /// The dependencies the manifest declares, in every section.
    dependencies: Vec<PackageDependency>,
    /// Each feature and what it enables, such as `dep:rustide-testkit`.
    features: BTreeMap<String, Vec<String>>,
}

impl WorkspacePackage {
    /// Returns the package name.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// Returns the identifier `cargo metadata` gives the package.
    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    /// Returns the dependencies the manifest declares, in every section.
    pub(crate) fn dependencies(&self) -> &[PackageDependency] {
        &self.dependencies
    }

    /// Returns whether the feature named `feature_name` enables the optional dependency named `dependency_name`.
    pub(crate) fn feature_enables_dependency(&self, feature_name: &str, dependency_name: &str) -> bool {
        let dependency_entry = format!("dep:{dependency_name}");
        self.features.get(feature_name).is_some_and(|enabled| enabled.iter().any(|entry| *entry == dependency_entry || entry == dependency_name))
    }
}

#[cfg(test)]
#[path = "../tests/unit/workspace_package.rs"]
mod tests;
