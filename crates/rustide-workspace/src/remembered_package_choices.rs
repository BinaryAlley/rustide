//! The [`RememberedPackageChoices`] type.

use serde_json::json;

use crate::{
    SolutionStateError, SolutionStateFolder,
    remembered_list::{read_list, write_list},
};

/// The name of the file in the solution's state folder.
const FILE_NAME: &str = "packages.json";

/// The kind that the file has to be of, and the field with the list, which has one entry.
const KIND: (&str, &str) = ("packages", "choices");

/// The longest name of a source, in characters (NUGET-065).
const LONGEST_NAME: usize = 256;

/// The field with the name of the source.
const SOURCE: &str = "source";
/// The field that says whether versions before a release count.
const PRERELEASE: &str = "prerelease";

/// What the user chose in the NuGet windows of a solution, as `packages.json` in its state folder keeps it (SOLSTATE-012, NUGET-007).
///
/// Reading and writing block, so they run on a background thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RememberedPackageChoices {
    /// The name of the source that is asked, or `None` for all of them.
    pub source: Option<String>,
    /// Whether versions before a release count.
    pub should_include_prerelease: bool,
}

impl RememberedPackageChoices {
    /// Reads what is remembered in `folder`, or returns `None` when nothing is, or nothing that makes sense.
    pub fn read(folder: &SolutionStateFolder) -> Option<Self> {
        let listed = read_list(folder, FILE_NAME, KIND)?;
        let choices = listed.first()?;
        let named = choices.get(SOURCE).and_then(|source| source.as_str());
        Some(Self {
            source: named.filter(|name| !name.is_empty() && name.chars().nth(LONGEST_NAME).is_none()).map(str::to_owned),
            should_include_prerelease: choices.get(PRERELEASE)?.as_bool()?,
        })
    }

    /// Remembers the choices in `folder`, in place of what was remembered. When they are the ones of a new solution the file goes, and nothing is created
    /// (SOLSTATE-004).
    ///
    /// # Errors
    ///
    /// Returns [`SolutionStateError::Unwritable`] when the folder says so.
    pub fn write(&self, folder: &SolutionStateFolder) -> Result<(), SolutionStateError> {
        let listed = if *self == Self::default() { Vec::new() } else { vec![json!({ SOURCE: self.source, PRERELEASE: self.should_include_prerelease })] };
        write_list(folder, FILE_NAME, KIND, listed)
    }
}
