//! Reading the text of a file in a commit, for the change marks of the editor (GITLINK-032).

use std::{ffi::OsString, io::Read as _, path::Path, process::Stdio};

use rustide_platform::path_from_bytes;
use rustide_user_interface::MAXIMUM_CHANGE_MARK_BYTES;

use crate::{GitProgram, RepositoryPath};

/// Returns the text of `path` in `commit` of the repository at `top_folder`, or `None` when it has no version there, Git cannot read it, or it is not text
/// within [`MAXIMUM_CHANGE_MARK_BYTES`]. Blocks, so it is called on a background thread (AGENTS.md rule 24).
pub(crate) fn read(program: &GitProgram, top_folder: &Path, commit: &str, path: &RepositoryPath) -> Option<String> {
    if program.is_missing() {
        return None;
    }
    let path = path_from_bytes(path.as_bytes())?;
    let mut object = OsString::from(format!("{commit}:"));
    object.push(path);
    let mut command = program.reading_command(&["cat-file", "blob"]);
    command.arg(&object).current_dir(top_folder).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().ok()?;
    let Some(mut stdout) = child.stdout.take() else {
        let _is_ended = child.kill();
        let _status = child.wait();
        return None;
    };
    let mut bytes = Vec::new();
    let limit = u64::try_from(MAXIMUM_CHANGE_MARK_BYTES).unwrap_or(u64::MAX).saturating_add(1);
    let read = (&mut stdout).take(limit).read_to_end(&mut bytes);
    drop(stdout);
    if read.is_err() || bytes.len() > MAXIMUM_CHANGE_MARK_BYTES {
        let _is_ended = child.kill();
        let _status = child.wait();
        return None;
    }
    let status = child.wait().ok()?;
    if !status.success() {
        return None;
    }
    String::from_utf8(bytes).ok()
}
