//! Where Git takes the hooks of a repository from, and whether an AI agent could change what runs there (GITBASE-101).

use std::{
    ffi::OsString,
    fs, io,
    path::{Component, MAIN_SEPARATOR_STR, Path, PathBuf, Prefix},
};

use rustide_platform::{PathDestination, path_from_bytes};
use rustide_user_interface::FileAccess;

use crate::{GitProgram, OperationRunner, history_read::run};

/// How the names of the examples end that Git puts beside the hooks. Git never runs them.
const EXAMPLE_ENDING: &str = "sample";

/// Returns the folder from which `runner` would take the hooks for an operation in the repository with the top folder `top_folder`, when it holds none and the
/// agent that `access` belongs to can put none there: the folder itself, without links, for [`OperationRunner::with_hooks_from`]. Returns `None` when there is
/// a hook, wherever that is, because a hook often calls files of the work tree, when the agent could add one, or when nobody can say either.
///
/// Every folder in the work tree counts as one that the agent can change, because an operation such as a checkout changes it. Git's own data folder does not.
/// This runs Git and reads the disk, so it belongs on a background thread.
pub(crate) fn hooks_kept_from_agent(runner: &dyn OperationRunner, top_folder: &Path, access: &FileAccess) -> Option<PathBuf> {
    let named = runner.hooks_folder(top_folder).inspect_err(|problem| tracing::warn!(%problem, "nobody knows where the hooks lie")).ok()?;
    let top_folder = PathDestination::of(top_folder);
    let (top_folder, access) = (top_folder.path()?, access.with_followed_folders());
    let is_kept = |destination: &PathDestination| {
        destination.path().is_some_and(|path| {
            let is_in_work_tree = destination.lies_in(top_folder) && !PathDestination::by_name(path).is_in_git_folder();
            !is_in_work_tree && access.check(path, Some(destination)).is_err()
        })
    };
    let destination = PathDestination::of(&named);
    let folder = ordinary_path(destination.path()?);
    // The path is written in another way than it was found, so it has to lead to the same place.
    let is_same = PathDestination::of(&folder).path() == destination.path();
    (is_same && is_kept(&destination) && !holds_hook(&folder).ok()?).then_some(folder)
}

/// Returns whether there is anything in `folder` that is not one of Git's examples. A folder that is not there holds nothing.
fn holds_hook(folder: &Path) -> io::Result<bool> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => return Ok(false),
        Err(error) => return Err(error),
    };
    for entry in entries {
        if entry?.path().extension().is_none_or(|ending| ending != EXAMPLE_ENDING) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Returns `path` as people and Git write it: without the beginning `\\?\` that Windows gives a path which was followed to its end.
fn ordinary_path(path: &Path) -> PathBuf {
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else { return path.to_path_buf() };
    let start = match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => format!("{}:", char::from(letter)),
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => format!(r"\\{}\{}", server.to_string_lossy(), share.to_string_lossy()),
        Prefix::Verbatim(_) | Prefix::DeviceNS(_) => return path.to_path_buf(),
    };
    let mut ordinary = PathBuf::from(start);
    ordinary.extend(components);
    ordinary
}

/// Asks `program` from which folder it takes the hooks of the repository with the top folder `top_folder`, by every configuration file that counts there.
///
/// # Errors
///
/// Returns what Git said when it did not answer.
pub(crate) fn read_hooks_folder(program: &GitProgram, top_folder: &Path) -> Result<PathBuf, String> {
    let output = run(program, top_folder, &["rev-parse", "--git-path", "hooks"])?;
    let line = output.strip_suffix(b"\n").unwrap_or(&output);
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let named = path_from_bytes(line).filter(|path| !path.as_os_str().is_empty());
    // Git runs hooks in the top folder, from where a relative path leads on.
    named.map(|path| top_folder.join(path)).ok_or_else(|| "Git did not say where the hooks lie.".to_owned())
}

/// Returns the setting that makes Git take its hooks from `folder`. Git writes slashes everywhere.
pub(crate) fn hooks_setting(folder: &Path) -> OsString {
    let mut setting = OsString::from("core.hooksPath=");
    match folder.to_str() {
        Some(text) => setting.push(text.replace(MAIN_SEPARATOR_STR, "/")),
        None => setting.push(folder),
    }
    setting
}

#[cfg(test)]
#[path = "../tests/unit/repository_hooks.rs"]
mod tests;
