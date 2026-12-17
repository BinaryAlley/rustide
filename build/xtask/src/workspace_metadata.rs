//! The [`WorkspaceMetadata`] type.

use anyhow::Context;

use crate::WorkspacePackage;

/// The crates of the workspace and the dependencies they declare, as `cargo metadata` reports them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceMetadata {
    /// The workspace crates, in the order `cargo metadata` lists them.
    packages: Vec<WorkspacePackage>,
}

impl WorkspaceMetadata {
    /// Reads the workspace crates from the JSON output of `cargo metadata --format-version 1`. Packages that are not workspace members are left out.
    ///
    /// # Errors
    ///
    /// Returns an error when `json` is not `cargo metadata` output in format version 1.
    pub fn from_json(json: &[u8]) -> anyhow::Result<Self> {
        let CargoMetadata { packages, workspace_members } = serde_json::from_slice(json).context("reading the output of cargo metadata")?;
        let packages = packages.into_iter().filter(|package| workspace_members.iter().any(|member| member == package.id())).collect();
        Ok(Self { packages })
    }

    /// Returns the workspace crates.
    pub(crate) fn packages(&self) -> &[WorkspacePackage] {
        &self.packages
    }

    /// Returns whether a workspace crate is named `package_name`.
    pub(crate) fn contains_package(&self, package_name: &str) -> bool {
        self.packages.iter().any(|package| package.name() == package_name)
    }
}

/// The parts of the `cargo metadata` output this crate reads.
#[derive(serde::Deserialize)]
struct CargoMetadata {
    /// Every package in the output.
    packages: Vec<WorkspacePackage>,
    /// The identifiers of the packages that are workspace members.
    workspace_members: Vec<String>,
}

#[cfg(test)]
#[path = "../tests/unit/workspace_metadata.rs"]
mod tests;
