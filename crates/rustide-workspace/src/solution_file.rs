//! The [`SolutionFile`] type.

use std::{
    fs,
    path::{MAIN_SEPARATOR_STR, Path, PathBuf},
};

use rustide_platform::{PathDestination, normalize_lexically};

use crate::{SolutionConfigurations, SolutionEntry, WorkspaceError, sln_reader, slnx_reader};

/// A solution file as read from disk: its folders, projects and solution items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolutionFile {
    /// The absolute path of the solution file.
    path: PathBuf,
    /// Where the path of the folder that holds the file led when the file was read.
    followed_folder: Option<PathBuf>,
    /// The solution's name: the file name without its extension.
    name: String,
    /// The top-level entries.
    entries: Vec<SolutionEntry>,
    /// The configurations and platforms of the solution, and how its projects map to their own.
    configurations: SolutionConfigurations,
}

impl SolutionFile {
    /// Reads the `.sln` or `.slnx` file at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError::SolutionFileUnreadable`] when the file cannot be read, and the errors of [`Self::parse`].
    pub fn read(path: &Path) -> Result<Self, WorkspaceError> {
        let bytes = fs::read(path).map_err(|error| WorkspaceError::SolutionFileUnreadable { path: path.to_path_buf(), reason: error.to_string() })?;
        let text = String::from_utf8_lossy(&bytes);
        let solution = Self::parse(path, &text)?;
        let followed_folder = PathDestination::of(solution.folder()).path().map(Path::to_path_buf);
        Ok(Self { followed_folder, ..solution })
    }

    /// Parses `text` as the solution file at `path`, choosing the format by the file's extension. Relative paths in the
    /// file are resolved against the file's folder.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError::UnsupportedSolutionFormat`] when the extension is neither `.sln` nor `.slnx`, and
    /// [`WorkspaceError::SolutionFileInvalid`] when the text is not a valid file of that format.
    pub fn parse(path: &Path, text: &str) -> Result<Self, WorkspaceError> {
        let text = text.trim_start_matches('\u{FEFF}');
        let folder = path.parent().unwrap_or_else(|| Path::new(""));
        let extension = path.extension().and_then(|extension| extension.to_str()).map(str::to_ascii_lowercase);
        let (entries, configurations) = match extension.as_deref() {
            Some("slnx") => slnx_reader::read_slnx_with_configurations(folder, text),
            Some("sln") => sln_reader::read_sln_with_configurations(folder, text),
            Some(_) | None => return Err(WorkspaceError::UnsupportedSolutionFormat { path: path.to_path_buf() }),
        }
        .map_err(|reason| WorkspaceError::SolutionFileInvalid { path: path.to_path_buf(), reason })?;
        let name = path.file_stem().map_or_default(|stem| stem.to_string_lossy().into_owned());
        Ok(Self { path: path.to_path_buf(), followed_folder: None, name, entries, configurations })
    }

    /// Returns the absolute path of the solution file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the folder that holds the solution file.
    pub fn folder(&self) -> &Path {
        self.path.parent().unwrap_or_else(|| Path::new(""))
    }

    /// Returns where the path of the folder that holds the solution file led when the file was read, since it can go through links. It is `None` when nobody
    /// can say, and for a file that was not read from disk.
    pub fn followed_folder(&self) -> Option<&Path> {
        self.followed_folder.as_deref()
    }

    /// Returns the solution's name: the file name without its extension.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the top-level entries.
    pub fn entries(&self) -> &[SolutionEntry] {
        &self.entries
    }

    /// Returns the configurations and platforms of the solution, and how its projects map to their own.
    pub const fn configurations(&self) -> &SolutionConfigurations {
        &self.configurations
    }

    /// Returns the absolute paths of every project in the solution, in the order the file lists them.
    pub fn project_paths(&self) -> Vec<PathBuf> {
        let mut project_paths = Vec::new();
        SolutionEntry::collect_project_paths(&self.entries, &mut project_paths);
        project_paths
    }
}

/// Returns `relative_path`, written with either kind of slash, resolved against `folder`, without `.` and `..` segments.
///
/// A project beside the solution's folder, named as `../tests/App.Tests/App.Tests.csproj`, is so named by where it is, which is
/// how the language host names the project's files. Paths that are compared part by part need that.
pub(crate) fn resolve_path(folder: &Path, relative_path: &str) -> PathBuf {
    normalize_lexically(&folder.join(relative_path.replace(['\\', '/'], MAIN_SEPARATOR_STR)))
}

/// Returns the file name of `path` without its extension, or the whole path when it has none.
pub(crate) fn file_stem_text(path: &Path) -> String {
    path.file_stem().map_or_else(|| path.to_string_lossy().into_owned(), |stem| stem.to_string_lossy().into_owned())
}

#[cfg(test)]
#[path = "../tests/unit/solution_file.rs"]
mod tests;
