//! The [`OperationFiles`] type.

use std::{
    fs::File,
    io::{self, Read as _},
    path::Path,
};

use crate::{OngoingOperationKind, OperationStep};

/// The most bytes of one file that are read. All of them hold a name or a number.
const MAXIMUM_LENGTH: u64 = 4 * 1024;

/// What Git has noted in the repository's data about a merge or the like that is in progress. It has no command that prints this for programs.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct OperationFiles {
    /// What is in progress.
    pub(crate) kind: OngoingOperationKind,
    /// Which commit a rebase is at.
    pub(crate) step: Option<OperationStep>,
    /// The branch whose commits a rebase moves. During other operations it is the one that is checked out.
    pub(crate) current_branch: Option<String>,
    /// The commit that a rebase began at.
    pub(crate) current_commit: Option<String>,
    /// The id of the commit on the other side.
    pub(crate) incoming_commit: String,
}

impl OperationFiles {
    /// Reads what is in progress from `data_folder`, or returns `None` when nothing is, or nothing that can be understood.
    pub(crate) fn read(data_folder: &Path) -> Option<Self> {
        // A rebase comes first, because it can note a single commit as well while it applies that.
        read_rebase(&data_folder.join("rebase-merge"), "msgnum", "end").or_else(|| read_rebase(&data_folder.join("rebase-apply"), "next", "last")).or_else(
            || {
                [
                    ("MERGE_HEAD", OngoingOperationKind::Merge),
                    ("CHERRY_PICK_HEAD", OngoingOperationKind::CherryPick),
                    ("REVERT_HEAD", OngoingOperationKind::Revert),
                ]
                .into_iter()
                .find_map(|(name, kind)| {
                    read_commit(data_folder, name).map(|incoming_commit| Self { kind, step: None, current_branch: None, current_commit: None, incoming_commit })
                })
            },
        )
    }
}

/// Reads the state of a rebase from `folder`, where the files `number` and `count` say how far it is. Applying patches uses the same folder as one kind of
/// rebase does, but then no branch is named.
fn read_rebase(folder: &Path, number: &str, count: &str) -> Option<OperationFiles> {
    let name = read_line(folder, "head-name")?;
    let read_number = |file: &str| read_line(folder, file)?.parse().ok();
    Some(OperationFiles {
        kind: OngoingOperationKind::Rebase,
        step: read_number(number).zip(read_number(count)).map(|(number, count)| OperationStep { number, count }),
        current_branch: name.strip_prefix("refs/heads/").map(str::to_owned),
        current_commit: read_commit(folder, "orig-head"),
        incoming_commit: read_commit(folder, "onto")?,
    })
}

/// Returns the id of a commit in the first line of the file `name` in `folder`. Anything else in its place is not passed on to Git, which could take it for
/// something else.
fn read_commit(folder: &Path, name: &str) -> Option<String> {
    read_line(folder, name).filter(|line| line.len() >= 40 && line.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// Returns the first line of the file `name` in `folder`, or `None` when there is none.
fn read_line(folder: &Path, name: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let read = File::open(folder.join(name)).and_then(|file| file.take(MAXIMUM_LENGTH).read_to_end(&mut bytes));
    if let Err(error) = read {
        if error.kind() != io::ErrorKind::NotFound {
            tracing::warn!(name, %error, "a file that says what is in progress in the repository could not be read");
        }
        return None;
    }
    String::from_utf8_lossy(&bytes).lines().next().map(str::to_owned)
}

#[cfg(test)]
#[path = "../tests/unit/operation_files.rs"]
mod tests;
