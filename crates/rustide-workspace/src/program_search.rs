//! Finding the program that Rustide starts by its name.

use std::{
    env,
    ffi::OsStr,
    path::{Path, PathBuf},
};

use rustide_platform::program_in_folder;

/// Returns the path at which to start `program`, or `None` when it is only a name and no absolute folder of the `PATH` has such a program. One that is named
/// with a folder is returned as it is, whether it is there or not.
///
/// Whoever starts a program by its name starts the path that this returns, and never the name itself: the operating system would also look in the relative
/// folders of the `PATH`, which lie below the folder in which Rustide was started or in which the program is to run, so that files of a stranger could be the
/// program (NEWPROJ-115).
pub fn find_program(program: &Path) -> Option<PathBuf> {
    find_program_in(program, env::var_os("PATH").as_deref())
}

/// Returns what [`find_program`] does when the `PATH` holds `folders`.
fn find_program_in(program: &Path, folders: Option<&OsStr>) -> Option<PathBuf> {
    if program.components().count() != 1 {
        return Some(program.to_path_buf());
    }
    env::split_paths(folders?).filter(|folder| folder.is_absolute()).find_map(|folder| program_in_folder(&folder, program.as_os_str()))
}

#[cfg(test)]
#[path = "../tests/unit/program_search.rs"]
mod tests;
