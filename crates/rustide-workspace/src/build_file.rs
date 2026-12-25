//! Which files MSBuild and the .NET SDK take by their names alone (MCPOPTIONS-061).

use std::path::Path;

/// The endings of files that MSBuild and the .NET SDK read by themselves, in lower case.
const BUILD_FILE_ENDINGS: [&str; 9] = [".sln", ".slnx", ".slnf", ".props", ".targets", ".tasks", ".rsp", ".user", "proj"];

/// The whole names of such files, in lower case.
const BUILD_FILE_NAMES: [&str; 2] = ["global.json", "nuget.config"];

/// How the names begin of files that MSBuild finds in the folders above a project, in lower case.
const FOLDER_FILE_START: &str = "directory.";

/// The endings of files whose names may begin with [`FOLDER_FILE_START`] and that MSBuild does not find, in lower case.
const OTHER_ENDINGS: [&str; 3] = [".cs", ".txt", ".md"];

/// Returns whether evaluating or building a project can read the file at `path` because of its name alone. The name counts as the file system takes it: in any
/// letter case, without dots and spaces at its end, and without the name of a stream after a colon.
pub fn is_build_file(path: &Path) -> bool {
    let Some(name) = path.file_name() else { return false };
    let name = name.to_string_lossy().to_lowercase();
    let name = name.split(':').next().unwrap_or_default().trim_end_matches(['.', ' ']);
    BUILD_FILE_NAMES.contains(&name)
        || BUILD_FILE_ENDINGS.iter().any(|ending| name.ends_with(ending))
        || (name.starts_with(FOLDER_FILE_START) && !OTHER_ENDINGS.iter().any(|ending| name.ends_with(ending)))
}

#[cfg(test)]
#[path = "../tests/unit/build_file.rs"]
mod tests;
