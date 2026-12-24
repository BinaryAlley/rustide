//! The [`BreakpointsFile`] type.

use std::path::{Path, PathBuf};

use rustide_platform::is_same_path;
use serde_json::{Map, Value, json};

use crate::{
    Breakpoint, BreakpointsFileError, SourcePosition,
    configuration_file::{ConfigurationFile, ConfigurationFileKind, FORMAT, take_newer_format},
};

/// The format that this Rustide reads and writes.
const CURRENT_FORMAT: u64 = 1;

/// The name of the list in the file.
const SOLUTIONS: &str = "solutions";

/// How many solutions the file remembers.
const CAPACITY: usize = 100;

/// The field of a solution with its path.
const PATH: &str = "path";
/// The field of a solution with its breakpoints.
const BREAKPOINTS: &str = "breakpoints";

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

    /// Reads the breakpoints of the solution at `solution_path`, in the order in which they were written. Without a file there are none, and entries that name
    /// no file or no statement are left out.
    ///
    /// # Errors
    ///
    /// Returns [`BreakpointsFileError::Unusable`] when the file cannot be read or makes no sense, after which it has another name; and
    /// [`BreakpointsFileError::Newer`] when a newer Rustide wrote it.
    pub fn read(&self, solution_path: &Path) -> Result<Vec<Breakpoint>, BreakpointsFileError> {
        let mut kept = self.file.read()?;
        self.check_format(&mut kept)?;
        let solutions = solutions_in(&kept);
        let entries = solutions.iter().find(|solution| is_for(solution, solution_path)).and_then(|solution| solution.get(BREAKPOINTS)?.as_array());
        Ok(entries.into_iter().flatten().filter_map(breakpoint_of).collect())
    }

    /// Writes `breakpoints` as those of the solution at `solution_path`, in place of the ones it had, and keeps the solutions written last. Those of other
    /// solutions stay. A new file takes the place of the old one in one step.
    ///
    /// # Errors
    ///
    /// Returns [`BreakpointsFileError::Unusable`] when the file cannot be read or written, and [`BreakpointsFileError::Newer`] when a newer Rustide wrote it.
    /// Either way the file is as it was.
    pub fn write(&self, solution_path: &Path, breakpoints: &[Breakpoint]) -> Result<(), BreakpointsFileError> {
        self.file.change(|kept| {
            self.check_format(kept)?;
            let mut solutions = solutions_in(kept);
            solutions.retain(|solution| !is_for(solution, solution_path));
            if !breakpoints.is_empty() {
                let entries: Vec<Value> = breakpoints.iter().map(value_of).collect();
                solutions.insert(0, json!({ PATH: solution_path.to_string_lossy(), BREAKPOINTS: entries }));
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

/// Returns `breakpoint` as the file holds it.
fn value_of(breakpoint: &Breakpoint) -> Value {
    let end = breakpoint.statement.end;
    json!({
        "file": breakpoint.path.to_string_lossy(),
        "line": breakpoint.line(),
        "column": breakpoint.column(),
        "endLine": end.line,
        "endColumn": end.column,
        "isEnabled": breakpoint.is_enabled,
    })
}

/// Returns the breakpoint that `value` holds, when it names a file and a statement.
fn breakpoint_of(value: &Value) -> Option<Breakpoint> {
    let path = PathBuf::from(value.get("file")?.as_str()?);
    let number = |name: &str| value.get(name)?.as_u64().and_then(|number| u32::try_from(number).ok()).filter(|number| *number > 0);
    let start = SourcePosition { line: number("line")?, column: Some(number("column")?) };
    let end = SourcePosition { line: number("endLine")?, column: Some(number("endColumn")?) };
    let is_enabled = value.get("isEnabled").and_then(Value::as_bool).unwrap_or(true);
    (path.is_absolute() && start < end).then_some(Breakpoint { path, statement: start..end, is_enabled })
}

#[cfg(test)]
#[path = "../tests/unit/breakpoints_file.rs"]
mod tests;
