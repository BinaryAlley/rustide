//! The [`RepositoryStatus`] type.

use std::io::{self, BufRead};

use crate::{ChangeKind, ChangeSection, ChangedFile, CommitCounts, ConflictKind, RepositoryPath, RepositorySnapshot};

/// What `git status --porcelain=v2 --branch -z` says about a repository. Git documents the format.
#[derive(Debug, Default)]
pub(crate) struct RepositoryStatus {
    /// The id of the commit that is checked out, or `None` while there is none yet.
    pub(crate) commit: Option<String>,
    /// The branch that is checked out, or `None` when a commit is checked out instead.
    pub(crate) branch: Option<String>,
    /// The name of the branch that the current one follows.
    pub(crate) followed_branch: Option<String>,
    /// How far the branch and the one it follows are apart, or `None` when one of them has no commit.
    pub(crate) commit_counts: Option<CommitCounts>,
    /// The changed files, sorted by path and section.
    pub(crate) files: Vec<ChangedFile>,
    /// The folders that hold nothing but ignored files, up to [`RepositorySnapshot::MAXIMUM_IGNORED_FOLDERS`] of them, to watch (GITBASE-013).
    pub(crate) ignored_folders: Vec<RepositoryPath>,
    /// Every folder that holds nothing but ignored files, for the status glyphs of the Solution Explorer (GITLINK-020).
    pub(crate) all_ignored_folders: Vec<RepositoryPath>,
    /// The ignored files that Git names one by one, sorted by path (GITLINK-020).
    pub(crate) ignored_files: Vec<RepositoryPath>,
}

impl RepositoryStatus {
    /// Reads the status from what Git prints.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`io::ErrorKind::InvalidData`] when that is not a whole status, and the error of `output` when it cannot be read.
    pub(crate) fn read(mut output: impl BufRead) -> io::Result<Self> {
        let mut status = Self::default();
        let mut record = Vec::new();
        while read_record(&mut output, &mut record)? {
            let (kind, rest) = record.split_at_checked(2).ok_or_else(|| invalid(&record))?;
            match kind {
                b"# " => status.add_header(&String::from_utf8_lossy(rest))?,
                b"1 " => status.add_changes(rest, 6, None)?,
                b"2 " => {
                    let entry = rest.to_vec();
                    if !read_record(&mut output, &mut record)? {
                        return Err(invalid(&entry));
                    }
                    status.add_changes(&entry, 7, Some(&to_path(&record)?))?;
                }
                b"u " => status.add_conflict(rest)?,
                b"? " => {
                    // A folder is another repository, which is one item (GITBASE-007).
                    let path = to_path(rest.strip_suffix(b"/").unwrap_or(rest))?;
                    // What a save that was cut off has left is no change of the user (GITBASE-099).
                    if !path.is_temporary_file() {
                        status.files.push(ChangedFile { path, old_path: None, section: ChangeSection::Changes, kind: ChangeKind::Added });
                    }
                }
                b"! " => status.add_ignored(rest)?,
                _ => return Err(invalid(&record)),
            }
        }
        // Git sorts each kind of entry, so this mostly merges what is sorted already.
        status.files.sort_by(|one, other| one.path.cmp(&other.path).then(one.section.cmp(&other.section)));
        status.ignored_folders.sort_unstable();
        status.all_ignored_folders.sort_unstable();
        status.ignored_files.sort_unstable();
        Ok(status)
    }

    /// Exchanges the sides of the conflicts. During a rebase, Git's "us" is the side the user's own commits are put on, which is the incoming one
    /// (GITCONFLICT-023).
    pub(crate) fn swap_conflict_sides(&mut self) {
        for file in &mut self.files {
            let ChangeKind::InConflict(conflict) = &mut file.kind else { continue };
            *conflict = match *conflict {
                ConflictKind::DeletedByIncoming => ConflictKind::DeletedByCurrent,
                ConflictKind::DeletedByCurrent => ConflictKind::DeletedByIncoming,
                ConflictKind::AddedByCurrent => ConflictKind::AddedByIncoming,
                ConflictKind::AddedByIncoming => ConflictKind::AddedByCurrent,
                both @ (ConflictKind::BothModified | ConflictKind::BothAdded | ConflictKind::BothDeleted) => both,
            };
        }
    }

    /// Takes in a header, which is about the branch. Git asks its readers to ignore those they do not know.
    fn add_header(&mut self, header: &str) -> io::Result<()> {
        let Some((name, value)) = header.split_once(' ') else { return Ok(()) };
        match name {
            "branch.oid" => self.commit = (value != "(initial)").then(|| value.to_owned()),
            "branch.head" => self.branch = (value != "(detached)").then(|| value.to_owned()),
            "branch.upstream" => self.followed_branch = Some(value.to_owned()),
            "branch.ab" => {
                let counts = value.split_once(' ').and_then(|(outgoing, incoming)| {
                    let outgoing = outgoing.strip_prefix('+')?.parse().ok()?;
                    let incoming = incoming.strip_prefix('-')?.parse().ok()?;
                    Some(CommitCounts { outgoing, incoming })
                });
                self.commit_counts = Some(counts.ok_or_else(|| invalid(header.as_bytes()))?);
            }
            _ => {}
        }
        Ok(())
    }

    /// Takes in a changed file, once for each section it is in: the first letter of `entry` is about what is staged, the second about what is on disk.
    /// `skipped_count` is the number of fields between the letters and the path. The old path belongs to the letter that says renamed or copied.
    fn add_changes(&mut self, entry: &[u8], skipped_count: usize, old_path: Option<&RepositoryPath>) -> io::Result<()> {
        let ([staged, on_disk], path) = letters_and_path(entry, skipped_count)?;
        for (letter, section) in [(staged, ChangeSection::Staged), (on_disk, ChangeSection::Changes)] {
            let kind = match letter {
                b'.' => continue,
                b'M' | b'T' => ChangeKind::Modified,
                b'A' => ChangeKind::Added,
                b'D' => ChangeKind::Deleted,
                b'R' => ChangeKind::Renamed,
                b'C' => ChangeKind::Copied,
                _ => return Err(invalid(entry)),
            };
            let old_path = old_path.filter(|_| matches!(kind, ChangeKind::Renamed | ChangeKind::Copied)).cloned();
            self.files.push(ChangedFile { path: path.clone(), old_path, section, kind });
        }
        Ok(())
    }

    /// Takes in a file in conflict. Git's "us" is the current side (GITCONFLICT-011).
    fn add_conflict(&mut self, entry: &[u8]) -> io::Result<()> {
        let (letters, path) = letters_and_path(entry, 8)?;
        let conflict = match &letters {
            b"UU" => ConflictKind::BothModified,
            b"AA" => ConflictKind::BothAdded,
            b"DD" => ConflictKind::BothDeleted,
            b"UD" => ConflictKind::DeletedByIncoming,
            b"DU" => ConflictKind::DeletedByCurrent,
            b"AU" => ConflictKind::AddedByCurrent,
            b"UA" => ConflictKind::AddedByIncoming,
            _ => return Err(invalid(entry)),
        };
        self.files.push(ChangedFile { path, old_path: None, section: ChangeSection::Unmerged, kind: ChangeKind::InConflict(conflict) });
        Ok(())
    }

    /// Takes in something that is ignored: a folder is kept for watching while there is room, and in the full list for status glyphs; anything else is an
    /// ignored file (GITBASE-013, GITLINK-020).
    fn add_ignored(&mut self, path: &[u8]) -> io::Result<()> {
        if let Some(folder) = path.strip_suffix(b"/") {
            let folder = to_path(folder)?;
            if self.ignored_folders.len() < RepositorySnapshot::MAXIMUM_IGNORED_FOLDERS {
                self.ignored_folders.push(folder.clone());
            }
            self.all_ignored_folders.push(folder);
        } else {
            self.ignored_files.push(to_path(path)?);
        }
        Ok(())
    }
}

/// Reads the next record, which ends with a zero byte, into `record` without that byte. Returns whether there was one.
pub(crate) fn read_record(output: &mut (impl BufRead + ?Sized), record: &mut Vec<u8>) -> io::Result<bool> {
    record.clear();
    if output.read_until(0, record)? == 0 {
        return Ok(false);
    }
    if record.pop() == Some(0) { Ok(true) } else { Err(invalid(record)) }
}

/// Returns the two letters that `entry` begins with, and the path behind the `skipped_count` fields that follow them.
fn letters_and_path(entry: &[u8], skipped_count: usize) -> io::Result<([u8; 2], RepositoryPath)> {
    let mut fields = entry.splitn(skipped_count.saturating_add(2), |byte| *byte == b' ');
    let letters = fields.next().and_then(|letters| letters.try_into().ok());
    let path = fields.nth(skipped_count);
    match (letters, path) {
        (Some(letters), Some(path)) => Ok((letters, to_path(path)?)),
        (_, _) => Err(invalid(entry)),
    }
}

/// Returns the path with the bytes `path`, of which there must be some.
fn to_path(path: &[u8]) -> io::Result<RepositoryPath> {
    if path.is_empty() { Err(invalid(path)) } else { Ok(RepositoryPath::from_bytes(path.to_vec())) }
}

/// Returns the error for `record`, which Git would not print.
fn invalid(record: &[u8]) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("git printed a status that cannot be understood: {:?}", String::from_utf8_lossy(record)))
}

#[cfg(test)]
#[path = "../tests/unit/repository_status.rs"]
mod tests;
