//! The [`PackageReferences`], [`ChangedPackageFiles`] and [`PackageFileNote`] types.

use std::path::Path;

use rustide_host_protocol::{PackageChange, PackageIdentity};

use crate::{
    PackageReferencesError,
    package_entries::{PackageEntries, PackageEntryKind, is_plain_version},
};

/// The references to packages that stand in the text of a project file itself, with the central file that has their versions if there is one, and how these
/// texts change with them (NUGET-054, NUGET-057).
///
/// Only the simple case is changed: one reference with one version or range, or with a central one, without a condition. This is about text alone: neither the
/// disk nor MSBuild is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageReferences {
    /// The references of the project.
    project: PackageEntries,
    /// The versions in the central file.
    central: Option<PackageEntries>,
}

/// The texts of the files after a change of packages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedPackageFiles {
    /// The text of the project file, which is the former one when only the central file changes.
    pub project_text: String,
    /// The text of the central file, or `None` when it stays as it is.
    pub central_text: Option<String>,
    /// What else there is to know about it.
    pub notes: Vec<PackageFileNote>,
}

/// What a person has to know about a change of packages besides which package gets which version (NUGET-034).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageFileNote {
    /// One version takes the place of a range or a floating version.
    RangeReplaced {
        /// The name of the package.
        package: String,
        /// The range, as the file has it.
        range: String,
        /// The version.
        version: String,
    },
    /// The central file gets another version, or one for a new package, which every project that follows it has then.
    CentralVersionChanged {
        /// The name of the package.
        package: String,
        /// What the file has now, or `None` for a new package.
        former: Option<String>,
        /// The version.
        version: String,
    },
    /// The central file names a package that is installed already, and its version stays.
    CentralVersionKept {
        /// The name of the package.
        package: String,
        /// The version or range in the file.
        version: String,
        /// The version that was chosen.
        chosen: String,
    },
}

impl PackageReferences {
    /// Reads `text`, which is that of the project file at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`PackageReferencesError::NotAProject`] when the text is not that of a project file.
    pub fn parse(path: &Path, text: &str) -> Result<Self, PackageReferencesError> {
        Ok(Self { project: PackageEntries::parse(path, text, PackageEntryKind::Reference)?, central: None })
    }

    /// Returns the references of a project whose versions are in the central file at `path` with `text`.
    ///
    /// # Errors
    ///
    /// Returns [`PackageReferencesError::NotAProject`] when the text is not that of such a file.
    pub fn with_central_versions(self, path: &Path, text: &str) -> Result<Self, PackageReferencesError> {
        let central = PackageEntries::parse(path, text, PackageEntryKind::CentralVersion)?;
        Ok(Self { project: self.project.into_central(), central: Some(central) })
    }

    /// Returns whether `version` is one version, not a range, a floating one or something else.
    pub fn is_plain_version(version: &str) -> bool {
        is_plain_version(version)
    }

    /// Returns the texts of the files once each of `changes` is made, in their order. Everything else stays as it is.
    ///
    /// # Errors
    ///
    /// Returns why the first change that is no simple case cannot be made (NUGET-057), as a [`PackageReferencesError`].
    pub fn with_changes(&self, changes: &[PackageChange]) -> Result<ChangedPackageFiles, PackageReferencesError> {
        let mut references = self.clone();
        let mut notes = Vec::new();
        for change in changes {
            match change {
                PackageChange::Install { package } => references.install(package, &mut notes)?,
                PackageChange::Update { package } => references.update(package, &mut notes)?,
                PackageChange::Uninstall { package_name } => references.project.remove(package_name)?,
            }
        }
        let central_text = references.central.filter(|central| Some(central) != self.central.as_ref()).map(|central| central.text().to_owned());
        Ok(ChangedPackageFiles { project_text: references.project.text().to_owned(), central_text, notes })
    }

    /// Adds a reference to `package`, and its version to the central file unless that names the package already.
    fn install(&mut self, package: &PackageIdentity, notes: &mut Vec<PackageFileNote>) -> Result<(), PackageReferencesError> {
        self.project.add(package)?;
        let Some(central) = &mut self.central else { return Ok(()) };
        let (name, chosen) = (package.name.clone(), package.version.clone());
        if central.names(&name) {
            let version = central.version_of(&name)?.unwrap_or_default();
            notes.push(PackageFileNote::CentralVersionKept { package: name, version, chosen });
        } else {
            central.add(package)?;
            notes.push(PackageFileNote::CentralVersionChanged { package: name, former: None, version: chosen });
        }
        Ok(())
    }

    /// Changes the version of `package` where it stands: in the project, or in the central file when the project has none of its own.
    fn update(&mut self, package: &PackageIdentity, notes: &mut Vec<PackageFileNote>) -> Result<(), PackageReferencesError> {
        let has_own_version = self.project.version_of(&package.name)?.is_some();
        let central = self.central.as_mut().filter(|_| !has_own_version);
        let is_central = central.is_some();
        let former = central.unwrap_or(&mut self.project).set_version(package)?;
        let (name, version) = (package.name.clone(), package.version.clone());
        if !is_plain_version(&former) {
            notes.push(PackageFileNote::RangeReplaced { package: name.clone(), range: former.clone(), version: version.clone() });
        }
        if is_central {
            notes.push(PackageFileNote::CentralVersionChanged { package: name, former: Some(former), version });
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/unit/package_references.rs"]
mod tests;
