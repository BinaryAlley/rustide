//! Finding a program in a folder by its name, as the operating system does.

use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

/// The endings of programs that Windows can start without another program that opens them.
#[cfg(windows)]
const STARTABLE_ENDINGS: [&str; 4] = [".COM", ".EXE", ".BAT", ".CMD"];

/// Returns the path of the program called `name` in `folder`, or `None` when the folder has none. On Windows the name may lack its ending: those that the
/// variable `PATHEXT` lists are tried in their order, except for files that only another program can open. Elsewhere the file has to be executable.
pub fn program_in_folder(folder: &Path, name: &OsStr) -> Option<PathBuf> {
    file_names(name).into_iter().map(|file_name| folder.join(file_name)).find(|path| is_program(path))
}

/// Returns the names that a file of the program `name` can have, in the order in which they count.
#[cfg(windows)]
fn file_names(name: &OsStr) -> Vec<OsString> {
    use std::env;

    file_names_with(name, &env::var("PATHEXT").unwrap_or_default())
}

/// Returns the names that a file of the program `name` can have, in the order in which they count.
#[cfg(not(windows))]
fn file_names(name: &OsStr) -> Vec<OsString> {
    vec![name.to_owned()]
}

/// Returns the names that a file of the program `name` can have when `PATHEXT` holds `listed`: the name itself if it has the ending of a program, and then the
/// name with each ending. A variable without any ending of a program counts as one that is not set.
#[cfg(windows)]
fn file_names_with(name: &OsStr, listed: &str) -> Vec<OsString> {
    let is_startable = |ending: &str| STARTABLE_ENDINGS.iter().any(|startable| startable.eq_ignore_ascii_case(ending));
    let mut endings: Vec<&str> = listed.split(';').map(str::trim).filter(|ending| is_startable(ending)).collect();
    if endings.is_empty() {
        endings = STARTABLE_ENDINGS.to_vec();
    }
    let has_ending = Path::new(name).extension().is_some_and(|ending| is_startable(&format!(".{}", ending.to_string_lossy())));
    let with_endings = endings.into_iter().map(|ending| {
        let mut file_name = name.to_owned();
        file_name.push(ending);
        file_name
    });
    has_ending.then(|| name.to_owned()).into_iter().chain(with_endings).collect()
}

/// Returns whether `path` is a file that can be started.
#[cfg(windows)]
fn is_program(path: &Path) -> bool {
    path.is_file()
}

/// Returns whether `path` is a file that can be started.
#[cfg(not(windows))]
fn is_program(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;

    path.metadata().is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(test)]
#[path = "../tests/unit/program_in_folder.rs"]
mod tests;
