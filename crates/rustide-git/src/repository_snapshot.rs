//! The [`RepositorySnapshot`] type.

use std::{
    borrow::Cow,
    collections::BTreeMap,
    path::{Component, Path, PathBuf, is_separator},
};

use crate::{
    BranchList, BranchReference, ChangeKind, ChangeSection, ChangedFile, OngoingOperation, Remote, RemoteAhead, RepositoryPath, Stash, TagInfo,
    changes_filter::ChangesFilter, history_types::LOCAL_BRANCHES,
};

/// Everything the Git parts show about a repository, as it was at one moment (GITBASE-010). It never changes; the next read makes a new one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositorySnapshot {
    /// The folder that holds the repository's files. It is written as the path of the solution's folder is, so that both can be compared.
    pub top_folder: PathBuf,
    /// The folders with the repository's own data, which change with a commit, a checkout or a fetch. A linked worktree has two, and they can lie outside of
    /// the top folder (GITBASE-002). One can also lie inside the top folder or inside another of these.
    pub data_folders: Vec<PathBuf>,
    /// The branch that is checked out, or `None` when a commit is checked out instead.
    pub branch: Option<String>,
    /// The whole id of the commit that is checked out, or `None` while there is no commit yet.
    pub commit: Option<String>,
    /// The branch on the server that the current one follows.
    pub followed_branch: Option<FollowedBranch>,
    /// How far the branch and the server are apart, or `None` in a repository without remotes (GITCHANGES-022).
    pub commit_counts: Option<CommitCounts>,
    /// The merge or the like that is in progress.
    pub ongoing_operation: Option<OngoingOperation>,
    /// The commit message that Git prepared for the merge or the like in progress, without its comments, or `None` when there is none (GITCONFLICT-025).
    pub prepared_message: Option<String>,
    /// The commit that is checked out, with its short id and its message, or `None` while there is none (GITCHANGES-071).
    pub last_commit: Option<LastCommit>,
    /// The changed files, sorted by the bytes of their paths and then by section.
    pub files: Vec<ChangedFile>,
    /// Folders that hold nothing but ignored files, such as build output: a change in them changes nothing here. There are at most
    /// [`RepositorySnapshot::MAXIMUM_IGNORED_FOLDERS`]; folders beyond those are not watched, which only costs reads (GITBASE-013).
    pub ignored_folders: Vec<RepositoryPath>,
    /// Every folder that holds nothing but ignored files, however many, for the status glyphs and the pending changes filter (GITLINK-020). The folders of
    /// [`Self::ignored_folders`] are among them.
    pub all_ignored_folders: Vec<RepositoryPath>,
    /// The files that Git ignores, when Git names them one by one, sorted by path (GITLINK-020). Ignored folders and what lies in them are in
    /// [`Self::ignored_folders`] and [`Self::all_ignored_folders`].
    pub ignored_files: Vec<RepositoryPath>,
    /// The stashes of the repository, newest first (GITSTASH-002, GITSTASH-030).
    pub stashes: Vec<Stash>,
    /// The tags of the repository, sorted by name without regard to case (GITHISTORY-091).
    pub tags: Vec<TagInfo>,
    /// The repository's remotes, in Git's order, with addresses without secrets (GITREMOTE-060, GITREMOTE-071).
    pub remotes: Vec<Remote>,
    /// The remote that the user's Git configuration names for pushing, when it names one (GITREMOTE-041).
    pub push_remote: Option<String>,
    /// For each remote that has a branch of the checked-out branch's name, the commits that only it has (GITREMOTE-044).
    pub server_ahead: Vec<RemoteAhead>,
    /// The content hashes of the files in conflict as they are on disk now, for telling an edited one later (GITCONFLICT-022).
    pub conflict_hashes: BTreeMap<RepositoryPath, u64>,
    /// The first line with a conflict marker of each file in conflict that has one (GITCONFLICT-021).
    pub conflict_markers: BTreeMap<RepositoryPath, usize>,
    /// The names of the local branches, as Git lists them, for checking a branch argument before asking (GITBRANCH-053, GITBRANCH-060).
    pub local_branch_names: Vec<String>,
    /// The names of the remote branches as the picker shows them, such as `origin/main`, for checking a branch argument before asking
    /// (GITBRANCH-053, GITBRANCH-060).
    pub remote_branch_names: Vec<String>,
}

impl RepositorySnapshot {
    /// The most ignored folders a snapshot holds for watching changes.
    pub const MAXIMUM_IGNORED_FOLDERS: usize = 1_000;

    /// Returns the repository's name: that of its top folder, or the whole path of one that has no name, such as a drive.
    pub(crate) fn name(&self) -> Cow<'_, str> {
        self.top_folder.file_name().unwrap_or(self.top_folder.as_os_str()).to_string_lossy()
    }

    /// Returns whether `name`, short or whole, names the branch that is checked out (GITBRANCH-073).
    pub(crate) fn is_current_branch(&self, name: &str) -> bool {
        self.branch.as_deref() == Some(name.strip_prefix(LOCAL_BRANCHES).unwrap_or(name))
    }

    /// Returns the branch that `name`, short or whole, stands for among the branches of `listing`, or among the names that the snapshot holds while the
    /// branches are not read, or `None` when there is none (GITBRANCH-073).
    pub(crate) fn named_branch(&self, listing: Option<&BranchList>, name: &str) -> Option<BranchReference> {
        let is_local = |short: &str| {
            let is_listed = listing.map_or_else(|| self.local_branch_names.iter().any(|known| known == short), |listing| listing.local_named(short).is_some());
            is_listed || self.branch.as_deref() == Some(short)
        };
        let is_remote =
            |short: &str| listing.map_or_else(|| self.remote_branch_names.iter().any(|known| known == short), |listing| listing.remote_named(short).is_some());
        BranchReference::named(name, is_local, is_remote)
    }

    /// Returns the place in the repository that `text`, an absolute path or its quoted form, names, or `None` for the top folder itself.
    ///
    /// # Errors
    ///
    /// Returns why it names none, in a sentence.
    pub(crate) fn named_place(&self, text: &str) -> Result<Option<RepositoryPath>, String> {
        named_place_in(&self.top_folder, text)
    }

    /// Returns the files that an operation on `section` has to name for `place`, sorted: the file there, or else all files below it, and all of the section
    /// without a place. A renamed file has two names.
    pub(crate) fn files_at(&self, section: ChangeSection, place: Option<&RepositoryPath>) -> Vec<RepositoryPath> {
        self.files_at_matching(section, place, None)
    }

    /// Returns the files of `section` at `place` whose names or folders contain `filter`, when there is text in the filter box (GITCHANGES-060).
    pub(crate) fn files_at_matching(&self, section: ChangeSection, place: Option<&RepositoryPath>, filter: Option<&ChangesFilter>) -> Vec<RepositoryPath> {
        let in_section = || self.files.iter().filter(|file| file.section == section && filter.is_none_or(|filter| filter.matches(&file.path)));
        let names = |file: &ChangedFile| {
            let old_path = file.old_path.clone().filter(|_| file.kind == ChangeKind::Renamed);
            [Some(file.path.clone()), old_path].into_iter().flatten()
        };
        let mut paths: Vec<RepositoryPath> = match place {
            Some(place) => {
                let exact: Vec<RepositoryPath> = in_section().filter(|file| file.path == *place).flat_map(names).collect();
                if exact.is_empty() { in_section().filter(|file| file.path.is_inside(place)).flat_map(names).collect() } else { exact }
            }
            None => in_section().flat_map(names).collect(),
        };
        paths.sort_unstable();
        paths.dedup();
        paths
    }

    /// Returns whether the last commit of the branch is already on a server branch (GITCHANGES-074). It is when the branch has no commits that the server
    /// does not have, in a repository with a remote that was fetched.
    pub(crate) fn is_last_commit_on_server(&self) -> bool {
        self.commit.is_some() && self.commit_counts.is_some_and(|counts| counts.outgoing == 0)
    }

    /// Returns the remote with `name`, if there is one.
    pub fn remote(&self, name: &str) -> Option<&Remote> {
        self.remotes.iter().find(|remote| remote.name == name)
    }

    /// Returns the remote whose branch the checked-out branch follows, if any (GITREMOTE-030, GITREMOTE-031).
    pub fn followed_remote(&self) -> Option<&Remote> {
        let followed = self.followed_branch.as_ref()?;
        self.remotes
            .iter()
            .filter(|remote| followed.name.strip_prefix(remote.name.as_str()).is_some_and(|rest| rest.starts_with('/')))
            .max_by_key(|remote| remote.name.len())
    }

    /// Returns the name of the branch that the checked-out branch follows, without its remote's name before it (GITREMOTE-032).
    pub fn followed_upstream_branch(&self) -> Option<&str> {
        let followed = self.followed_branch.as_ref()?;
        match self.followed_remote() {
            Some(remote) => followed.name.strip_prefix(remote.name.as_str()).and_then(|rest| rest.strip_prefix('/')),
            None => followed.name.split_once('/').map(|(_, branch)| branch),
        }
    }

    /// Returns the remote that Fetch and Pull would use: the one the branch follows, without one the only remote there is, or `origin` (GITREMOTE-031).
    pub fn chosen_fetch_remote(&self) -> Option<&Remote> {
        self.followed_remote().or_else(|| (self.remotes.len() == 1).then(|| self.remotes.first()).flatten()).or_else(|| self.remote("origin"))
    }

    /// Returns the remote that Push would use: the one the user's configuration sets for pushing, then as [`Self::chosen_fetch_remote`] (GITREMOTE-041).
    pub fn chosen_push_remote(&self) -> Option<&Remote> {
        self.push_remote.as_deref().and_then(|name| self.remote(name)).or_else(|| self.chosen_fetch_remote())
    }

    /// Returns whether the branch follows a branch that is on the server (GITREMOTE-010).
    pub(crate) fn follows_server_branch(&self) -> bool {
        self.branch.is_some() && self.followed_branch.as_ref().is_some_and(|followed| !followed.is_gone) && self.followed_remote().is_some()
    }

    /// Returns the page that Open in Browser opens: that of the remote the branch follows, or else of `origin` (GITREMOTE-021).
    pub fn web_page_url(&self) -> Option<String> {
        let remote = self.followed_remote().or_else(|| self.remote("origin"))?;
        remote.web_page_url()
    }

    /// Returns the commits that the branch `branch` on `remote` has and the checked-out branch does not, when they are known (GITREMOTE-044).
    pub fn remote_ahead(&self, remote: &str, branch: &str) -> Option<&RemoteAhead> {
        self.server_ahead.iter().find(|ahead| ahead.remote == remote && ahead.branch == branch)
    }

    /// Returns the path in the repository of the open document at `path`, or `None` when it is not in it or lies in Git's own data. Letters that differ only in
    /// their case count as the same: a document can be open under another spelling than Git knows, and what it has not saved must not be overlooked
    /// (GITBASE-050).
    pub(crate) fn document_path(&self, path: &Path) -> Option<RepositoryPath> {
        document_path_in(&self.top_folder, path)
    }

    /// Returns whether `path`, an absolute one, is one of the ignored folders that are watched ([`Self::ignored_folders`]) or lies in one, so that a
    /// change there changes nothing here.
    pub(crate) fn is_ignored(&self, path: &Path) -> bool {
        if self.ignored_folders.is_empty() {
            return false;
        }
        let Some(path_inside) = path.strip_prefix(&self.top_folder).ok().and_then(to_repository_path) else { return false };
        // The operating system reports a folder itself when something in it has changed. A file that took its place need not be ignored.
        self.ignored_folders.iter().any(|folder| path_inside.is_inside(folder) || (path_inside == *folder && path.is_dir()))
    }
}

/// Returns the place in the repository with the top folder `top_folder` that `text`, an absolute path or its quoted form, names, or `None` for that folder
/// itself.
///
/// # Errors
///
/// Returns why it names none, in a sentence.
pub(crate) fn named_place_in(top_folder: &Path, text: &str) -> Result<Option<RepositoryPath>, String> {
    let is_quoted = text.starts_with('"');
    let quoted = if is_quoted {
        RepositoryPath::from_text(text).ok_or_else(|| format!("{text} is not a path in the quoted form that Git prints."))?
    } else {
        RepositoryPath::from_bytes(text.as_bytes().to_vec())
    };
    let place = match str::from_utf8(quoted.as_bytes()) {
        Ok(path) if !Path::new(path).is_absolute() => return Err(format!("The path has to be absolute, and \"{path}\" is not.")),
        Ok(path) => Path::new(path).strip_prefix(top_folder).ok().and_then(to_repository_path),
        Err(_) => path_below(top_folder, quoted.as_bytes(), <[u8]>::eq),
    };
    let place = place.ok_or_else(|| format!("{text} is not in the repository {}.", top_folder.display()))?;
    Ok((!place.as_bytes().is_empty()).then_some(place))
}

/// Returns the path in the repository with the top folder `top_folder` of `path`, or `None` when it lies elsewhere or in Git's own data. Letters that
/// differ only in their case count as the same.
pub(crate) fn document_path_in(top_folder: &Path, path: &Path) -> Option<RepositoryPath> {
    let document = path_below(top_folder, path.as_os_str().as_encoded_bytes(), <[u8]>::eq_ignore_ascii_case)?;
    let is_git_data = document.as_bytes().split(|byte| *byte == b'/').any(|name| name.eq_ignore_ascii_case(b".git"));
    (!is_git_data).then_some(document)
}

/// Returns the part of `path` below `top_folder`, or `None` when it lies elsewhere; `is_same` compares the names of the top folder.
fn path_below(top_folder: &Path, path: &[u8], is_same: fn(&[u8], &[u8]) -> bool) -> Option<RepositoryPath> {
    let top_folder = with_slashes(top_folder.as_os_str().as_encoded_bytes());
    let path = with_slashes(path);
    let (beginning, rest) = path.split_at_checked(top_folder.len())?;
    let rest = rest.strip_prefix(b"/")?;
    let is_plain = rest.split(|byte| *byte == b'/').all(|name| !matches!(name, b"" | b"." | b".."));
    (is_same(beginning, &top_folder) && is_plain).then(|| RepositoryPath::from_bytes(rest.to_vec()))
}

/// The last commit of the branch, as amending needs it (GITCHANGES-071).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastCommit {
    /// The short id of the commit, such as `1a2b3c4d`.
    pub short_id: String,
    /// The whole message of the commit.
    pub message: String,
}

/// The branch on the server that a branch follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowedBranch {
    /// Its name with the remote's, such as `origin/main`.
    pub name: String,
    /// Whether it was deleted on the server. The commits are then counted as for a branch that follows none.
    pub is_gone: bool,
}

/// How many commits only one side has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommitCounts {
    /// The commits the server does not have yet. For a branch that follows none, the commits that are on no server branch.
    pub outgoing: u64,
    /// The commits that were fetched and are not in the branch yet.
    pub incoming: u64,
}

/// Returns the bytes of a path with slashes between its names, as Git writes them on every system.
fn with_slashes(path: &[u8]) -> Vec<u8> {
    path.iter().map(|byte| if byte.is_ascii() && is_separator(char::from(*byte)) { b'/' } else { *byte }).collect()
}

/// Returns the path in the repository for `path`, which is relative to the top folder, or `None` when it leads elsewhere.
fn to_repository_path(path: &Path) -> Option<RepositoryPath> {
    let names: Option<Vec<&[u8]>> = path
        .components()
        .map(|component| match component {
            Component::Normal(name) => Some(name.as_encoded_bytes()),
            Component::Prefix(_) | Component::RootDir | Component::CurDir | Component::ParentDir => None,
        })
        .collect();
    names.map(|names| RepositoryPath::from_bytes(names.join(&b'/')))
}

#[cfg(test)]
#[path = "../tests/unit/repository_snapshot.rs"]
mod tests;
