//! The [`RepositorySnapshotFixture`] type.

use std::{collections::BTreeMap, path::PathBuf};

use rustide_testkit::{DeterministicRandom, Override};

use crate::{
    ChangeKind, ChangeSection, ChangedFile, CommitCounts, FollowedBranch, LastCommit, OngoingOperation, Remote, RemoteAhead, RepositoryPath,
    RepositorySnapshot, Stash, TagInfo,
};

/// Creates [`RepositorySnapshot`] values for tests.
#[derive(Debug, Default)]
pub struct RepositorySnapshotFixture {
    /// The random source for generated values.
    random: DeterministicRandom,
    /// How many random snapshots were made, which tells their commits apart.
    count: u64,
}

impl RepositorySnapshotFixture {
    /// Creates a snapshot with random values: a branch that follows one on the server, with changed files and nothing in progress.
    pub fn create(&mut self) -> RepositorySnapshot {
        self.create_with(RepositorySnapshotOverrides::default())
    }

    /// Creates a snapshot from the values pinned in `overrides`, and random values for the rest.
    pub fn create_with(&mut self, overrides: RepositorySnapshotOverrides) -> RepositorySnapshot {
        self.count = self.count.saturating_add(1);
        let top_folder = overrides.top_folder.resolve(|| PathBuf::from("/repositories").join(self.random.identifier(1..=12)));
        let branch = overrides.branch.resolve(|| Some(self.random.identifier(1..=20)));
        let commit = overrides.commit.resolve(|| Some(format!("{:040x}", self.count)));
        let last_commit = overrides
            .last_commit
            .resolve(|| commit.as_ref().map(|commit| LastCommit { short_id: commit.chars().take(8).collect(), message: "The last commit".to_owned() }));
        let ignored_folders = overrides.ignored_folders.resolve(Vec::new);
        let all_ignored_folders = overrides.all_ignored_folders.resolve(|| ignored_folders.clone());
        let followed_branch =
            overrides.followed_branch.resolve(|| branch.as_ref().map(|name| FollowedBranch { name: format!("origin/{name}"), is_gone: false }));
        let remotes = overrides.remotes.resolve(|| {
            let remote_name = followed_branch.as_ref().and_then(|followed| followed.name.split_once('/')).map(|(name, _)| name.to_owned());
            remote_name.map_or_default(|name| vec![Remote::new(name, "https://example.invalid/repository.git", None)])
        });
        RepositorySnapshot {
            data_folders: overrides.data_folders.resolve(|| vec![top_folder.join(".git")]),
            commit,
            followed_branch,
            commit_counts: overrides.commit_counts.resolve(|| Some(CommitCounts { outgoing: self.count, incoming: 0 })),
            ongoing_operation: overrides.ongoing_operation.resolve(|| None),
            prepared_message: overrides.prepared_message.resolve(|| None),
            last_commit,
            files: overrides.files.resolve(|| {
                let count = self.random.usize_in(1..=5);
                (0..count).map(|index| modified_file(&format!("{index}-{}.txt", self.random.identifier(1..=8)))).collect()
            }),
            ignored_folders,
            all_ignored_folders,
            ignored_files: overrides.ignored_files.resolve(Vec::new),
            stashes: overrides.stashes.resolve(Vec::new),
            tags: overrides.tags.resolve(Vec::new),
            remotes,
            push_remote: overrides.push_remote.resolve(|| None),
            server_ahead: overrides.server_ahead.resolve(Vec::new),
            conflict_hashes: overrides.conflict_hashes.resolve(BTreeMap::new),
            conflict_markers: overrides.conflict_markers.resolve(BTreeMap::new),
            local_branch_names: overrides.local_branch_names.resolve(Vec::new),
            remote_branch_names: overrides.remote_branch_names.resolve(Vec::new),
            branch,
            top_folder,
        }
    }

    /// Creates `count` snapshots with random values.
    pub fn create_many(&mut self, count: usize) -> Vec<RepositorySnapshot> {
        (0..count).map(|_| self.create()).collect()
    }
}

/// Returns a file that was changed and not staged.
fn modified_file(path: &str) -> ChangedFile {
    ChangedFile { path: RepositoryPath::from_bytes(path.as_bytes().to_vec()), old_path: None, section: ChangeSection::Changes, kind: ChangeKind::Modified }
}

/// The values to pin when [`RepositorySnapshotFixture::create_with`] creates a [`RepositorySnapshot`]. Every field left at [`Override::Random`] gets a random
/// valid value.
#[derive(Debug, Default)]
pub struct RepositorySnapshotOverrides {
    /// The folder that holds the repository's files.
    pub top_folder: Override<PathBuf>,
    /// The folders with the repository's own data.
    pub data_folders: Override<Vec<PathBuf>>,
    /// The branch that is checked out.
    pub branch: Override<Option<String>>,
    /// The commit that is checked out.
    pub commit: Override<Option<String>>,
    /// The branch on the server that the current one follows.
    pub followed_branch: Override<Option<FollowedBranch>>,
    /// How far the branch and the server are apart.
    pub commit_counts: Override<Option<CommitCounts>>,
    /// The operation in progress.
    pub ongoing_operation: Override<Option<OngoingOperation>>,
    /// The commit message that Git prepared.
    pub prepared_message: Override<Option<String>>,
    /// The last commit of the branch.
    pub last_commit: Override<Option<LastCommit>>,
    /// The changed files.
    pub files: Override<Vec<ChangedFile>>,
    /// The folders that hold nothing but ignored files, for watching them.
    pub ignored_folders: Override<Vec<RepositoryPath>>,
    /// Every folder that holds nothing but ignored files, for status glyphs.
    pub all_ignored_folders: Override<Vec<RepositoryPath>>,
    /// The files that Git ignores.
    pub ignored_files: Override<Vec<RepositoryPath>>,
    /// The stashes, newest first.
    pub stashes: Override<Vec<Stash>>,
    /// The tags of the repository.
    pub tags: Override<Vec<TagInfo>>,
    /// The repository's remotes.
    pub remotes: Override<Vec<Remote>>,
    /// The remote that the user's configuration sets for pushing.
    pub push_remote: Override<Option<String>>,
    /// The commits that branches of remotes have and the checked-out branch does not.
    pub server_ahead: Override<Vec<RemoteAhead>>,
    /// The content hashes of the files in conflict.
    pub conflict_hashes: Override<BTreeMap<RepositoryPath, u64>>,
    /// The first line with a conflict marker of each file in conflict that has one.
    pub conflict_markers: Override<BTreeMap<RepositoryPath, usize>>,
    /// The names of the local branches.
    pub local_branch_names: Override<Vec<String>>,
    /// The names of the remote branches, as the picker shows them.
    pub remote_branch_names: Override<Vec<String>>,
}
