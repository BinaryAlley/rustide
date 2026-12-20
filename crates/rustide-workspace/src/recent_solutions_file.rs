//! The [`RecentSolutionsFile`] type.

use std::path::{Path, PathBuf};

use rustide_platform::is_same_path;
use serde_json::{Map, Value};

use crate::{
    RecentSolutionChange, RecentSolutionsFileError,
    configuration_file::{ConfigurationFile, ConfigurationFileKind, FORMAT, take_newer_format},
};

/// The format that this Rustide reads and writes. It goes up only when an older Rustide would misread the file.
const CURRENT_FORMAT: u64 = 1;

/// The name of the list in the file.
const SOLUTIONS: &str = "solutions";

/// The file beside the settings that keeps which solutions were open last, the last one first (RECENTSLN-005). Several Rustides can use it at once.
///
/// Reading and writing block, so they run on a background thread, never on the user interface thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentSolutionsFile {
    /// The file.
    file: ConfigurationFile,
}

impl RecentSolutionsFile {
    /// How many solutions the file keeps: as many as a user can have shown, so that those come back when the user wants to see more.
    pub const CAPACITY: usize = 24;

    /// Names the file in `folder`, where neither has to exist.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { file: ConfigurationFile::new(ConfigurationFileKind::RecentSolutions, folder.into()) }
    }

    /// Returns where the file is.
    pub fn path(&self) -> &Path {
        self.file.path()
    }

    /// Reads the list. Without a file it is empty, and what is no full path in it is left out.
    ///
    /// # Errors
    ///
    /// Returns [`RecentSolutionsFileError::Unusable`] when the file cannot be read or makes no sense, after which it has another name; and
    /// [`RecentSolutionsFileError::Newer`] when a newer Rustide wrote it.
    pub fn read(&self) -> Result<Vec<PathBuf>, RecentSolutionsFileError> {
        let mut kept = self.file.read()?;
        self.check_format(&mut kept)?;
        Ok(solutions_in(&kept))
    }

    /// Makes `change` in the list that is in the file now, whoever wrote it, and returns the new list. Everything else in the file stays. A new file takes
    /// the place of the old one in one step.
    ///
    /// # Errors
    ///
    /// Returns [`RecentSolutionsFileError::Unusable`] when the file cannot be read or written, and [`RecentSolutionsFileError::Newer`] when a newer Rustide
    /// wrote it. Either way the file is as it was.
    pub fn change(&self, change: &RecentSolutionChange) -> Result<Vec<PathBuf>, RecentSolutionsFileError> {
        let mut solutions = Vec::new();
        self.file.change(|kept| {
            self.check_format(kept)?;
            solutions = solutions_in(kept);
            change.apply(&mut solutions);
            let paths = solutions.iter().filter_map(|path| path.to_str()).map(Value::from).collect();
            kept.insert(FORMAT.to_owned(), CURRENT_FORMAT.into());
            kept.insert(SOLUTIONS.to_owned(), Value::Array(paths));
            Ok::<(), RecentSolutionsFileError>(())
        })?;
        Ok(solutions)
    }

    /// Takes the number of the format out of `kept`.
    ///
    /// # Errors
    ///
    /// Returns [`RecentSolutionsFileError::Newer`] when it is higher than the one that this Rustide knows.
    fn check_format(&self, kept: &mut Map<String, Value>) -> Result<(), RecentSolutionsFileError> {
        take_newer_format(kept, CURRENT_FORMAT).map_or(Ok(()), |format| Err(RecentSolutionsFileError::Newer { path: self.path().to_path_buf(), format }))
    }
}

/// Returns the solutions in `kept`, each once.
fn solutions_in(kept: &Map<String, Value>) -> Vec<PathBuf> {
    let mut solutions: Vec<PathBuf> = Vec::new();
    let listed = kept.get(SOLUTIONS).and_then(Value::as_array).into_iter().flatten();
    for path in listed.filter_map(Value::as_str).map(PathBuf::from).filter(|path| path.is_absolute()) {
        if solutions.len() < RecentSolutionsFile::CAPACITY && !solutions.iter().any(|solution| is_same_path(solution, &path)) {
            solutions.push(path);
        }
    }
    solutions
}
