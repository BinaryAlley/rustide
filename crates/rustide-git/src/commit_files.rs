//! Reading the files that a commit or a stash changes (GITHISTORY-091, GITSTASH-026).

use std::{path::Path, process::Command};

use crate::{ChangeKind, CommitFile, GitMessage, GitProgram, RepositoryPath};

/// Returns the files that `commit` changes in the repository at `top_folder`, with what happened to each. A stash's files are those of the stash against
/// the commit it is based on, new files included (GITSTASH-026). Blocks, so it is called on a background thread (AGENTS.md rule 24).
pub(crate) fn read(program: &GitProgram, top_folder: &Path, commit: &str) -> Result<Vec<CommitFile>, GitMessage> {
    if program.is_missing() {
        return Err(GitMessage::from_output(b"Git was not found on this computer."));
    }
    if commit.is_empty() || commit.starts_with('-') {
        return Err(GitMessage::from_output(format!("{commit} is not a commit.").as_bytes()));
    }
    // The dashes end the names of commits: a file can be called like one.
    let output = if is_stashed(program, top_folder, commit) {
        run_reading(program, top_folder, &["stash", "show", "--name-status", "-z", "--include-untracked", commit])?
    } else {
        let parent = format!("{commit}^1");
        let has_parent = run_reading(program, top_folder, &["rev-parse", "--verify", "--quiet", &parent]).is_ok();
        if has_parent {
            run_reading(program, top_folder, &["diff", "--name-status", "-z", "-M", &parent, commit, "--"])?
        } else {
            run_reading(program, top_folder, &["diff-tree", "--no-commit-id", "-r", "--root", "--name-status", "-z", "-M", commit, "--"])?
        }
    };
    parse_name_status_z(&output)
}

/// Returns whether `commit` is one of the repository's stashes.
fn is_stashed(program: &GitProgram, top_folder: &Path, commit: &str) -> bool {
    let Ok(output) = run_reading(program, top_folder, &["stash", "list", "--format=%H", "-z"]) else {
        return false;
    };
    output.split(|byte| *byte == 0).any(|id| id == commit.as_bytes())
}

/// Runs Git with `arguments`, which change nothing, and returns what it wrote to its standard output.
fn run_reading(program: &GitProgram, top_folder: &Path, arguments: &[&str]) -> Result<Vec<u8>, GitMessage> {
    finish_reading(program.reading_command(arguments).current_dir(top_folder))
}

/// Runs `command`, a Git that changes nothing, and returns what it wrote to its standard output.
pub(crate) fn finish_reading(command: &mut Command) -> Result<Vec<u8>, GitMessage> {
    let output = command.output().map_err(|error| GitMessage::from_output(format!("Git could not be run: {error}").as_bytes()))?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let mut written = output.stdout;
    written.extend_from_slice(&output.stderr);
    Err(GitMessage::from_output(&written))
}

/// Returns the files of one `--name-status -z` listing, sorted by path (GITSTASH-026, GITHISTORY-091).
pub(crate) fn parse_name_status_z(output: &[u8]) -> Result<Vec<CommitFile>, GitMessage> {
    let mut fields = output.split(|byte| *byte == 0).filter(|field| !field.is_empty());
    let mut files = Vec::new();
    while let Some(status) = fields.next() {
        let kind = match status.first() {
            Some(b'A') => ChangeKind::Added,
            Some(b'D') => ChangeKind::Deleted,
            Some(b'R') => ChangeKind::Renamed,
            Some(b'C') => ChangeKind::Copied,
            Some(b'M' | b'T') => ChangeKind::Modified,
            _ => return Err(invalid_listing()),
        };
        let first = fields.next().ok_or_else(invalid_listing)?;
        match kind {
            ChangeKind::Renamed | ChangeKind::Copied => {
                let second = fields.next().ok_or_else(invalid_listing)?;
                files.push(CommitFile { path: RepositoryPath::from_bytes(second.to_vec()), old_path: Some(RepositoryPath::from_bytes(first.to_vec())), kind });
            }
            ChangeKind::Modified | ChangeKind::Added | ChangeKind::Deleted | ChangeKind::InConflict(_) => {
                files.push(CommitFile { path: RepositoryPath::from_bytes(first.to_vec()), old_path: None, kind });
            }
        }
    }
    files.sort_by(|one, other| one.path.cmp(&other.path));
    Ok(files)
}

/// Returns how many files a `--name-status -z` listing holds.
pub(crate) fn count_listing(output: &[u8]) -> u64 {
    parse_name_status_z(output).map_or(0, |files| u64::try_from(files.len()).unwrap_or(u64::MAX))
}

/// Returns what Git wrote when its list of changed files cannot be understood.
fn invalid_listing() -> GitMessage {
    GitMessage::from_output(b"Git printed a list of changed files that cannot be understood.")
}

#[cfg(test)]
#[path = "../tests/unit/commit_files.rs"]
mod tests;
