//! The [`BranchTree`] type: the rows of the branches and tags tree of the Git Repository window (GITHISTORY-010 to GITHISTORY-016).

use std::collections::BTreeMap;

use crate::{BranchInfo, CommitCounts, RefsReading, compared_commits_read::REMOTE_BRANCHES, history_types::LOCAL_BRANCHES};

/// The section of the branches tree that a row belongs to, which Alt+Up and Alt+Down move between (GITHISTORY-016).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TreeSection {
    /// The repository row and the local branches.
    Local,
    /// The branches of the server.
    Remotes,
    /// The tags.
    Tags,
}

/// What a row of the branches tree stands for.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum BranchRowKind {
    /// The repository row.
    Repository,
    /// A folder, with its key, such as `local/feature` or `remotes/origin/feature`.
    Folder(String),
    /// A local branch.
    LocalBranch(String),
    /// A branch of the server, named as the state names it, such as `origin/main`.
    RemoteBranch(String),
    /// The folder of the tags.
    Tags,
    /// A tag.
    Tag(String),
}

impl BranchRowKind {
    /// Returns the row of `branch`.
    pub(crate) fn of_branch(branch: &BranchInfo) -> Self {
        if branch.is_remote { Self::RemoteBranch(branch.name.clone()) } else { Self::LocalBranch(branch.name.clone()) }
    }

    /// Returns the whole name of the branch that the row stands for, such as `refs/heads/main`, if it stands for one.
    pub(crate) fn ref_name(&self) -> Option<String> {
        match self {
            Self::LocalBranch(name) => Some(format!("{LOCAL_BRANCHES}{name}")),
            Self::RemoteBranch(name) => Some(format!("{REMOTE_BRANCHES}{name}")),
            Self::Repository | Self::Folder(_) | Self::Tags | Self::Tag(_) => None,
        }
    }

    /// Returns the key that names the row in states and selection.
    pub(crate) fn key(&self) -> String {
        match self {
            Self::Repository => "repository".to_owned(),
            Self::Folder(key) => format!("folder:{key}"),
            Self::LocalBranch(name) => format!("branch:{name}"),
            Self::RemoteBranch(name) => format!("remote:{name}"),
            Self::Tags => "tags".to_owned(),
            Self::Tag(name) => format!("tag:{name}"),
        }
    }
}

/// One visible row of the branches tree (GITHISTORY-011).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BranchTreeRow {
    /// What it stands for.
    pub(crate) kind: BranchRowKind,
    /// How deep it stands; the repository row is 0.
    pub(crate) depth: usize,
    /// The text of the row, such as `cart-total` for a branch in the folder `feature`.
    pub(crate) text: String,
    /// The dimmer text after the repository's name, such as the current branch in parentheses.
    pub(crate) suffix: Option<String>,
    /// The glyph.
    pub(crate) icon: &'static str,
    /// Whether the row has children that are shown (true), hidden (false), or none (None).
    pub(crate) expansion: Option<bool>,
    /// Whether the text is bold, as the current branch is.
    pub(crate) is_bold: bool,
    /// The glyph at the right of the current branch's row, which stands for outgoing and incoming commits (GITHISTORY-012).
    pub(crate) trailing_icon: Option<&'static str>,
    /// Outgoing and incoming commits shown at the right of the current branch's row, such as `3 / 0`.
    pub(crate) counts: Option<String>,
    /// The whole name, for the tooltip.
    pub(crate) tooltip: String,
    /// The section of the tree it belongs to.
    pub(crate) section: TreeSection,
}

/// The expanded state of the tree's folders (GITHISTORY-011).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BranchTreeView {
    /// Folders whose expanded state differs from what it is at first; folders start expanded, and the remotes and the tags collapsed.
    pub(crate) expanded: BTreeMap<String, bool>,
}

impl BranchTreeView {
    /// Returns whether the folder with `key` is expanded.
    pub(crate) fn is_expanded(&self, key: &str) -> bool {
        self.expanded.get(key).copied().unwrap_or_else(|| !is_collapsed_at_first(key))
    }

    /// Turns the folder with `key` from expanded to collapsed or the other way.
    pub(crate) fn toggle(&mut self, key: &str) {
        let is_now = !self.is_expanded(key);
        self.set_expanded(key, is_now);
    }

    /// Sets the folder with `key` to expanded or collapsed.
    pub(crate) fn set_expanded(&mut self, key: &str, is_expanded: bool) {
        self.expanded.insert(key.to_owned(), is_expanded);
    }
}

/// Returns whether the folder with `key` starts collapsed: the branches of each remote and the tags (GITHISTORY-011).
pub(crate) fn is_collapsed_at_first(key: &str) -> bool {
    key == "tags" || (key.starts_with("remotes/") && key.matches('/').count() == 1)
}

/// The branches and tags tree (GITHISTORY-011).
#[derive(Debug, Clone, Default)]
pub(crate) struct BranchTree {
    /// The visible rows, top to bottom.
    pub(crate) rows: Vec<BranchTreeRow>,
}

/// A folder of the tree: the folders below it and the branches that end in it, with the leaf text of each.
#[derive(Debug, Clone, Default)]
struct Folder {
    /// Subfolders by name.
    folders: BTreeMap<String, Self>,
    /// Indices of the branches that end at this folder and the text of their last part.
    branches: Vec<(usize, String)>,
}

impl Folder {
    /// Adds the branch with `index`, called `name`, below the folders that its slashes name.
    fn insert(&mut self, index: usize, name: &str) {
        let mut parts: Vec<&str> = name.split('/').filter(|part| !part.is_empty()).collect();
        if parts.is_empty() {
            parts.push(name);
        }
        let leaf = parts.pop().unwrap_or(name).to_owned();
        let mut folder = self;
        for part in parts {
            folder = folder.folders.entry(part.to_owned()).or_default();
        }
        folder.branches.push((index, leaf));
    }

    /// Returns whether anything below it, or it, holds a branch whose `name` that `is_matching` accepts.
    fn has_matching(&self, branches: &[&BranchInfo], is_matching: &impl Fn(&str) -> bool) -> bool {
        self.branches.iter().any(|(index, _)| branches.get(*index).is_some_and(|branch| is_matching(&branch.name)))
            || self.folders.values().any(|child| child.has_matching(branches, is_matching))
    }
}

impl BranchTree {
    /// Builds the visible rows from `refs`, `repository_name`, `counts` of the current branch, the filter `filter_text` and the expanded state
    /// of the folders in `view`.
    #[expect(clippy::too_many_lines, reason = "the tree's local, remote and tag sections are built in the order the tree shows them")]
    pub(crate) fn build(refs: &RefsReading, repository_name: &str, counts: Option<CommitCounts>, filter_text: &str, view: &BranchTreeView) -> Self {
        let filter = filter_text.trim().to_lowercase();
        let is_matching = |name: &str| filter.is_empty() || name.to_lowercase().contains(&filter);
        let is_expanded = |key: &str| !filter.is_empty() || view.is_expanded(key);
        let is_repository_expanded = is_expanded("repository");
        let current = refs.current_branch().map(|branch| branch.name.clone());
        let repository_text = if let Some(name) = &current { format!("{repository_name} ({name})") } else { repository_name.to_owned() };
        let mut rows = vec![BranchTreeRow {
            kind: BranchRowKind::Repository,
            depth: 0,
            text: repository_name.to_owned(),
            suffix: current.as_ref().map(|name| format!(" ({name})")),
            icon: "repository",
            expansion: Some(is_repository_expanded),
            is_bold: false,
            trailing_icon: None,
            counts: None,
            tooltip: repository_text,
            section: TreeSection::Local,
        }];
        if !is_repository_expanded {
            return Self { rows };
        }
        let local: Vec<&BranchInfo> = refs.branches.iter().filter(|branch| !branch.is_remote).collect();
        let mut local_root = Folder::default();
        for (index, branch) in local.iter().enumerate() {
            local_root.insert(index, &branch.name);
        }
        let mut path = Vec::new();
        push_local(&mut rows, "local", 1, &local_root, &local, &is_matching, &is_expanded, counts.as_ref(), current.as_deref(), &mut path);
        push_leaves(&mut rows, 1, &local_root, &local, &is_matching, counts.as_ref(), current.as_deref());
        let mut remote_names: Vec<String> = Vec::new();
        for branch in refs.branches.iter().filter(|branch| branch.is_remote) {
            let remote = branch.remote_and_branch().map_or_else(|| branch.name.clone(), |(remote, _)| remote.to_owned());
            if !remote_names.contains(&remote) {
                remote_names.push(remote);
            }
        }
        remote_names.sort_by_key(|name| name.to_lowercase());
        for remote in remote_names {
            let branches: Vec<&BranchInfo> =
                refs.branches.iter().filter(|branch| branch.is_remote && branch.remote_and_branch().is_some_and(|(name, _)| name == remote)).collect();
            if !filter.is_empty() && !branches.iter().any(|branch| is_matching(&branch.name)) {
                continue;
            }
            let folder_key = format!("remotes/{remote}");
            let folder_is_expanded = is_expanded(&folder_key);
            rows.push(BranchTreeRow {
                kind: BranchRowKind::Folder(folder_key.clone()),
                depth: 1,
                text: format!("remotes/{remote}"),
                suffix: None,
                icon: "folder-closed",
                expansion: Some(folder_is_expanded),
                is_bold: false,
                trailing_icon: None,
                counts: None,
                tooltip: format!("remotes/{remote}"),
                section: TreeSection::Remotes,
            });
            if !folder_is_expanded {
                continue;
            }
            let mut remote_root = Folder::default();
            for (index, branch) in branches.iter().enumerate() {
                let short = branch.remote_and_branch().map_or(branch.name.as_str(), |(_, short)| short);
                remote_root.insert(index, short);
            }
            push_remote(&mut rows, &folder_key, 2, &remote_root, &branches, &remote, &is_matching, &is_expanded, &mut Vec::new());
            push_remote_leaves(&mut rows, 2, &remote_root, &branches, &is_matching);
        }
        let tags: Vec<&crate::TagInfo> = refs.tags.iter().filter(|tag| is_matching(&tag.name)).collect();
        if tags.is_empty() && !filter.is_empty() {
            return Self { rows };
        }
        let tags_is_expanded = is_expanded("tags");
        rows.push(BranchTreeRow {
            kind: BranchRowKind::Tags,
            depth: 1,
            text: "tags".to_owned(),
            suffix: None,
            icon: "folder-closed",
            expansion: Some(tags_is_expanded),
            is_bold: false,
            trailing_icon: None,
            counts: None,
            tooltip: "tags".to_owned(),
            section: TreeSection::Tags,
        });
        if tags_is_expanded {
            for tag in tags {
                rows.push(BranchTreeRow {
                    kind: BranchRowKind::Tag(tag.name.clone()),
                    depth: 2,
                    text: tag.name.clone(),
                    suffix: None,
                    icon: "tag",
                    expansion: None,
                    is_bold: false,
                    trailing_icon: None,
                    counts: None,
                    tooltip: tag.name.clone(),
                    section: TreeSection::Tags,
                });
            }
        }
        Self { rows }
    }
}

/// Pushes the rows of the local branches in `folder` at `depth`, where `key_prefix` is the folder's key.
#[expect(clippy::too_many_arguments, reason = "the recursive builder keeps the state of the tree in one place")]
fn push_local(
    rows: &mut Vec<BranchTreeRow>,
    key_prefix: &str,
    depth: usize,
    folder: &Folder,
    branches: &[&BranchInfo],
    is_matching: &impl Fn(&str) -> bool,
    is_expanded: &impl Fn(&str) -> bool,
    counts: Option<&CommitCounts>,
    current: Option<&str>,
    path: &mut Vec<String>,
) {
    for (name, child) in &folder.folders {
        if !child.has_matching(branches, is_matching) {
            continue;
        }
        let key = format!("{key_prefix}/{name}");
        let folder_is_expanded = is_expanded(&key);
        path.push(name.clone());
        rows.push(BranchTreeRow {
            kind: BranchRowKind::Folder(key.clone()),
            depth,
            text: name.clone(),
            suffix: None,
            icon: "folder-closed",
            expansion: Some(folder_is_expanded),
            is_bold: false,
            trailing_icon: None,
            counts: None,
            tooltip: path.join("/"),
            section: TreeSection::Local,
        });
        if folder_is_expanded {
            push_local(rows, &key, depth + 1, child, branches, is_matching, is_expanded, counts, current, path);
            push_leaves(rows, depth + 1, child, branches, is_matching, counts, current);
        }
        path.pop();
    }
}

/// Pushes the branch rows that end in `folder` at `depth`.
#[expect(clippy::too_many_arguments, reason = "the builder keeps the state of the tree in one place")]
fn push_leaves(
    rows: &mut Vec<BranchTreeRow>,
    depth: usize,
    folder: &Folder,
    branches: &[&BranchInfo],
    is_matching: &impl Fn(&str) -> bool,
    counts: Option<&CommitCounts>,
    current: Option<&str>,
) {
    for (index, leaf) in &folder.branches {
        let Some(branch) = branches.get(*index) else { continue };
        if !is_matching(&branch.name) {
            continue;
        }
        rows.push(branch_row(branch, leaf, depth, false, counts, current));
    }
}

/// Returns the row of a branch with the leaf text `text`.
fn branch_row(branch: &BranchInfo, text: &str, depth: usize, is_remote: bool, counts: Option<&CommitCounts>, current: Option<&str>) -> BranchTreeRow {
    let is_current = current == Some(branch.name.as_str());
    let icon = match (is_remote, branch.upstream.is_some()) {
        (true, _) => "branch-remote",
        (false, true) => "branch-following",
        (false, false) => "branch",
    };
    let counts_text = (is_current && !is_remote).then(|| counts.map(|counts| format!("{} / {}", counts.outgoing, counts.incoming))).flatten();
    BranchTreeRow {
        kind: if is_remote { BranchRowKind::RemoteBranch(branch.name.clone()) } else { BranchRowKind::LocalBranch(branch.name.clone()) },
        depth,
        text: text.to_owned(),
        suffix: None,
        icon,
        expansion: None,
        is_bold: is_current,
        trailing_icon: is_current.then_some("outgoing-incoming"),
        counts: counts_text,
        tooltip: branch.name.clone(),
        section: if is_remote { TreeSection::Remotes } else { TreeSection::Local },
    }
}

/// Pushes the rows of the branches of `remote` in `folder` at `depth`.
#[expect(clippy::too_many_arguments, reason = "the recursive builder keeps the state of the tree in one place")]
fn push_remote(
    rows: &mut Vec<BranchTreeRow>,
    key_prefix: &str,
    depth: usize,
    folder: &Folder,
    branches: &[&BranchInfo],
    remote: &str,
    is_matching: &impl Fn(&str) -> bool,
    is_expanded: &impl Fn(&str) -> bool,
    path: &mut Vec<String>,
) {
    for (name, child) in &folder.folders {
        if !child.has_matching(branches, is_matching) {
            continue;
        }
        let key = format!("{key_prefix}/{name}");
        let folder_is_expanded = is_expanded(&key);
        path.push(name.clone());
        rows.push(BranchTreeRow {
            kind: BranchRowKind::Folder(key.clone()),
            depth,
            text: name.clone(),
            suffix: None,
            icon: "folder-closed",
            expansion: Some(folder_is_expanded),
            is_bold: false,
            trailing_icon: None,
            counts: None,
            tooltip: format!("{remote}/{}", path.join("/")),
            section: TreeSection::Remotes,
        });
        if folder_is_expanded {
            push_remote(rows, &key, depth + 1, child, branches, remote, is_matching, is_expanded, path);
            push_remote_leaves(rows, depth + 1, child, branches, is_matching);
        }
        path.pop();
    }
}

/// Pushes the rows of the branches of the server that end in `folder` at `depth`.
fn push_remote_leaves(rows: &mut Vec<BranchTreeRow>, depth: usize, folder: &Folder, branches: &[&BranchInfo], is_matching: &impl Fn(&str) -> bool) {
    for (index, leaf) in &folder.branches {
        let Some(branch) = branches.get(*index) else { continue };
        if !is_matching(&branch.name) {
            continue;
        }
        rows.push(branch_row(branch, leaf, depth, true, None, None));
    }
}

#[cfg(test)]
#[path = "../tests/unit/history_tree.rs"]
mod tests;
