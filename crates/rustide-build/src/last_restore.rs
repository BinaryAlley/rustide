//! What a restore leaves behind for one project: [`LastRestore`], [`written_files`] and [`content_mark`].

use std::{
    fs::File,
    hash::{DefaultHasher, Hasher as _},
    io::{self, Read as _},
    path::{Path, PathBuf},
};

use rustide_platform::is_on_another_computer;
use serde_json::Value;

/// The file in which NuGet notes how its last restore of a project ended. Its time is that of the restore (RESTORE-003).
pub(crate) const RESULTS_FILE: &str = "project.nuget.cache";

/// The longest [`RESULTS_FILE`] that is read. It has one line for each package, so that of a large project has some hundred kilobytes.
pub(crate) const MAXIMUM_RESULTS_LENGTH: u64 = 16 * 1_024 * 1_024;

/// How many bytes of a file are read at once.
const READ_LENGTH: usize = 64 * 1_024;

/// What NuGet has noted about its last restore of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LastRestore {
    /// Whether it succeeded.
    pub(crate) has_succeeded: bool,
    /// The absolute paths of the files that are there when the project's packages are complete.
    pub(crate) package_files: Vec<PathBuf>,
}

impl LastRestore {
    /// Reads what is noted in `folder`, or returns `None` when nothing is there or it cannot be understood. A file that names a package on another computer
    /// than `folder` is on is not understood either: anybody may have written it, and only NuGet, which knows where packages are, goes there.
    pub(crate) fn read(folder: &Path) -> Option<Self> {
        let mut content = Vec::new();
        let length = File::open(folder.join(RESULTS_FILE)).ok()?.take(MAXIMUM_RESULTS_LENGTH + 1).read_to_end(&mut content).ok()?;
        if u64::try_from(length).is_ok_and(|read| read > MAXIMUM_RESULTS_LENGTH) {
            return None;
        }
        let noted = serde_json::from_slice::<Value>(&content).ok()?;
        let packages = noted.get("expectedPackageFiles")?.as_array()?;
        let package_files = packages.iter().map(|package| package.as_str().map(PathBuf::from)).collect::<Option<Vec<PathBuf>>>()?;
        let are_near = package_files.iter().all(|package| package.is_absolute() && !is_on_another_computer(package, folder));
        are_near.then_some(Self { has_succeeded: noted.get("success")?.as_bool()?, package_files })
    }
}

/// Returns the files, other than [`RESULTS_FILE`], that a restore of the project at `project` writes to `folder` and that a build and the language services
/// read.
pub(crate) fn written_files(folder: &Path, project: &Path) -> [PathBuf; 3] {
    let project_file = project.file_name().unwrap_or_default().to_string_lossy();
    [folder.join("project.assets.json"), folder.join(format!("{project_file}.nuget.g.props")), folder.join(format!("{project_file}.nuget.g.targets"))]
}

/// Returns a number that stands for the content of the file at `path`, or `None` when it cannot be read. It tells one content from another within one run of
/// Rustide.
pub(crate) fn content_mark(path: &Path) -> Option<u64> {
    let mut file = File::open(path).ok()?;
    let mut hasher = DefaultHasher::new();
    let mut buffer = vec![0; READ_LENGTH];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => return Some(hasher.finish()),
            Ok(length) => hasher.write(buffer.get(..length)?),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/last_restore.rs"]
mod tests;
