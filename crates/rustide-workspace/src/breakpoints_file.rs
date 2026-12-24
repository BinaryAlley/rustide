//! The [`BreakpointsFile`] type.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use rustide_platform::is_same_path;
use serde_json::{Map, Value};

use crate::{
    BreakpointsFileError, KeptBreakpoints,
    breakpoint_entries::{EntryLimits, entries_in, put_entries},
    configuration_file::{ConfigurationFile, ConfigurationFileKind, FORMAT, take_newer_format},
    would_wait_for_itself,
};

/// The format that this Rustide reads and writes.
const CURRENT_FORMAT: u64 = 1;

/// The name of the list in the file.
const SOLUTIONS: &str = "solutions";

/// How many solutions the file remembers.
const CAPACITY: usize = 100;

/// The field of a solution with its path.
const PATH: &str = "path";

/// The user's own file is read as a whole.
const EVERYTHING: EntryLimits = EntryLimits { breakpoints: usize::MAX, groups: usize::MAX };

/// The file beside the settings that keeps the breakpoints of each solution, so that they are the user's own and never in a repository (BREAKPOINT-004,
/// BREAKPOINT-017). Several Rustides can use it at once.
///
/// Reading and writing block, so they run on a background thread, never on the user interface thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakpointsFile {
    /// The file.
    file: ConfigurationFile,
}

impl BreakpointsFile {
    /// Names the file in `folder`, where neither has to exist.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { file: ConfigurationFile::new(ConfigurationFileKind::Breakpoints, folder.into()) }
    }

    /// Returns where the file is.
    pub fn path(&self) -> &Path {
        self.file.path()
    }

    /// Reads the breakpoints and groups of the solution at `solution_path`, the breakpoints in the order in which they were written. Without a file there are
    /// none, and entries that name no file or no statement are left out. So are settings that make no sense, while their breakpoint stays (BREAKPOINT-080).
    ///
    /// The identifier of a breakpoint does not outlive Rustide, so what a breakpoint waits for is named here by its place among those that are returned,
    /// counted from one.
    ///
    /// # Errors
    ///
    /// Returns [`BreakpointsFileError::Unusable`] when the file cannot be read or makes no sense, after which it has another name; and
    /// [`BreakpointsFileError::Newer`] when a newer Rustide wrote it.
    pub fn read(&self, solution_path: &Path) -> Result<KeptBreakpoints, BreakpointsFileError> {
        let mut kept = self.file.read()?;
        self.check_format(&mut kept)?;
        let solutions = solutions_in(&kept);
        let Some(solution) = solutions.iter().find(|solution| is_for(solution, solution_path)) else { return Ok(KeptBreakpoints::default()) };
        let absolute = |file: &str| Some(PathBuf::from(file)).filter(|path| path.is_absolute());
        Ok(entries_in(solution, EVERYTHING, absolute).0)
    }

    /// Writes `of_solution` as the breakpoints and groups of the solution at `solution_path`, in place of the ones it had, and keeps the solutions written
    /// last. Those of other solutions stay. A new file takes the place of the old one in one step. What a breakpoint waits for is named by its place in
    /// `of_solution`, counted from one, as [`Self::read`] returns it.
    ///
    /// # Errors
    ///
    /// Returns [`BreakpointsFileError::Unusable`] when the file cannot be read or written, and [`BreakpointsFileError::Newer`] when a newer Rustide wrote it.
    /// Either way the file is as it was.
    pub fn write(&self, solution_path: &Path, of_solution: &KeptBreakpoints) -> Result<(), BreakpointsFileError> {
        self.file.change(|kept| {
            self.check_format(kept)?;
            let mut solutions = solutions_in(kept);
            solutions.retain(|solution| !is_for(solution, solution_path));
            if !of_solution.is_empty() {
                let mut fields = Map::new();
                fields.insert(PATH.to_owned(), solution_path.to_string_lossy().into());
                put_entries(&mut fields, of_solution, |breakpoint| Some(breakpoint.path.to_string_lossy().into_owned()));
                solutions.insert(0, Value::Object(fields));
            }
            solutions.truncate(CAPACITY);
            kept.insert(FORMAT.to_owned(), CURRENT_FORMAT.into());
            kept.insert(SOLUTIONS.to_owned(), Value::Array(solutions));
            Ok::<(), BreakpointsFileError>(())
        })
    }

    /// Takes the number of the format out of `kept`.
    ///
    /// # Errors
    ///
    /// Returns [`BreakpointsFileError::Newer`] when it is higher than the one that this Rustide knows.
    fn check_format(&self, kept: &mut Map<String, Value>) -> Result<(), BreakpointsFileError> {
        take_newer_format(kept, CURRENT_FORMAT).map_or(Ok(()), |format| Err(BreakpointsFileError::Newer { path: self.path().to_path_buf(), format }))
    }
}

/// Returns the solutions in `kept`, in order.
fn solutions_in(kept: &Map<String, Value>) -> Vec<Value> {
    kept.get(SOLUTIONS).and_then(Value::as_array).into_iter().flatten().cloned().collect()
}

/// Returns whether `solution` is the entry of the solution at `path`.
fn is_for(solution: &Value, path: &Path) -> bool {
    solution.get(PATH).and_then(Value::as_str).is_some_and(|known| is_same_path(Path::new(known), path))
}

#[cfg(test)]
#[path = "../tests/unit/breakpoints_file.rs"]
mod tests;
