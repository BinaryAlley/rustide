//! Reading the branches of a repository with Git, away from the user interface thread (GITBRANCH-003, GITBRANCH-072).

use std::{path::PathBuf, sync::Arc};

use crate::{
    BranchList, BranchListing, GitMessage, GitProgram, RepositoryReading,
    branch_list::{LOG_FORMAT, REF_FORMAT, parse_refs, unique_commits},
    repository_read::{GitRun, RepositoryRead, read_text},
    running_program::RunningProgram,
};

/// Returns the branches of the repository whose top folder is `top_folder`, and the commits that are on each local branch only (GITBRANCH-071).
pub(crate) fn read_branch_list(program: GitProgram, top_folder: PathBuf, running: Arc<RunningProgram>) -> BranchListing {
    let read = RepositoryRead::new(program, top_folder, running);
    let refs = match read.run_in_folder(&["for-each-ref", REF_FORMAT, "refs/heads", "refs/remotes"], read_text).and_then(GitRun::into_output) {
        Ok(refs) => refs,
        Err(reading) => return BranchListing::Unreadable { message: reading_message(reading) },
    };
    let branches = parse_refs(&refs);
    if branches.is_empty() {
        return BranchListing::Ready(Box::default());
    }
    let log = match read
        .run_in_folder(&["log", "--branches", "--remotes", "--topo-order", "--no-color", "-z", LOG_FORMAT], read_text)
        .and_then(GitRun::into_output)
    {
        Ok(log) => log,
        Err(reading) => return BranchListing::Unreadable { message: reading_message(reading) },
    };
    let unique_commits = unique_commits(&branches, &log);
    BranchListing::Ready(Box::new(BranchList::new(branches, unique_commits)))
}

/// Returns what Git said about why the branches could not be read.
fn reading_message(reading: RepositoryReading) -> GitMessage {
    match reading {
        RepositoryReading::Unreadable { message } => message,
        RepositoryReading::NoRepository => GitMessage::from_output(b"The solution is not in a Git repository."),
        RepositoryReading::GitNotFound => GitMessage::from_output(b"Git was not found on this computer."),
        RepositoryReading::GitTooOld { installed, needed } => {
            GitMessage::from_output(format!("Rustide needs Git {needed} or later. This computer has {installed}.").as_bytes())
        }
        RepositoryReading::Ready(_) => GitMessage::from_output(b"The repository cannot be used."),
    }
}
