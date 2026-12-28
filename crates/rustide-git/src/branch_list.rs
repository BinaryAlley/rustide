//! The [`BranchList`] type and how the output of Git becomes it (GITBRANCH-003, GITBRANCH-071, GITBRANCH-072).

use std::collections::{BTreeMap, HashMap};

use crate::{Branch, BranchCommit, BranchReference, UniqueCommits, branch::compare_names, commit_date::iso_date_text};

/// The field separator of the records that Git prints for `for-each-ref` and `log`.
const FIELD_SEPARATOR: char = '\u{1f}';

/// The local branches and the branches last seen on servers, with the commits that are on each local branch only (GITBRANCH-071).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BranchList {
    /// The branches: all local ones, then all remote ones, each sorted by name without regard to case (GITBRANCH-071).
    pub branches: Vec<Branch>,
    /// The commits that are on one local branch only, by its name (GITBRANCH-052).
    pub unique_commits: BTreeMap<String, UniqueCommits>,
}

impl BranchList {
    /// Creates the list from `branches`, sorted as the branches state is, and the commits that are on one local branch only.
    pub(crate) fn new(branches: Vec<Branch>, unique_commits: BTreeMap<String, UniqueCommits>) -> Self {
        let mut branches = branches;
        sort_branches(&mut branches);
        Self { branches, unique_commits }
    }

    /// Returns the branch that `name` stands for: a whole name, or one as the picker shows it, preferring a local branch when both have it (GITBRANCH-073).
    pub(crate) fn named(&self, name: &str) -> Option<&Branch> {
        match BranchReference::named(name, |short| self.local_named(short).is_some(), |short| self.remote_named(short).is_some())? {
            BranchReference::Local(short) => self.local_named(&short),
            BranchReference::Remote(short) => self.remote_named(&short),
            BranchReference::Revision(_) => None,
        }
    }

    /// Returns the local branch named `name`.
    pub(crate) fn local_named(&self, name: &str) -> Option<&Branch> {
        self.branches.iter().find(|branch| !branch.is_remote && branch.name == name)
    }

    /// Returns the remote branch named `name`, such as `origin/main`.
    pub(crate) fn remote_named(&self, name: &str) -> Option<&Branch> {
        self.branches.iter().find(|branch| branch.is_remote && branch.name == name)
    }

    /// Returns the commits that are on the local branch `name` only, when they are known.
    pub(crate) fn unique_commits_of(&self, name: &str) -> Option<&UniqueCommits> {
        self.unique_commits.get(name)
    }

    /// Returns whether there is any remote branch.
    pub(crate) fn has_remote_branches(&self) -> bool {
        self.branches.iter().any(|branch| branch.is_remote)
    }
}

/// Sorts `branches` as GITBRANCH-071 says: all local ones, then all remote ones, each by name without regard to case.
pub(crate) fn sort_branches(branches: &mut [Branch]) {
    branches.sort_by(|one, other| one.is_remote.cmp(&other.is_remote).then_with(|| compare_names(&one.name, &other.name)));
}

/// What one record of `git for-each-ref` with the fields that [`parse_refs`] expects holds.
struct RefRecord<'text> {
    /// The full reference name, such as `refs/heads/main`.
    reference: &'text str,
    /// The whole id of the commit the reference points at.
    commit: &'text str,
    /// The name of the author of the commit.
    author_name: &'text str,
    /// The e-mail address of the author.
    author_email: &'text str,
    /// The date of the author's commit, in the ISO 8601 form.
    date: &'text str,
    /// The first line of the commit's message.
    subject: &'text str,
    /// The full reference name of the branch it follows, when it follows one.
    upstream: &'text str,
    /// What Git says about how far it is from the branch it follows, such as `[ahead 1, behind 2]` or `[gone]`.
    track: &'text str,
    /// The reference this one points at when it is a symbolic reference, such as `origin/HEAD`.
    symref: &'text str,
}

/// Returns the fields that `git for-each-ref` prints for [`parse_refs`], with the separator between them.
pub(crate) const REF_FORMAT: &str = "--format=%(refname)%1F%(objectname)%1F%(authorname)%1F%(authoremail:trim)%1F%(authordate:raw)%1F%(subject)%1F%(upstream)%1F%(upstream:track)%1F%(symref)%00";

/// Reads the local and remote branches from what `git for-each-ref` printed with [`REF_FORMAT`] (GITBRANCH-003, GITBRANCH-004, GITBRANCH-071).
pub(crate) fn parse_refs(text: &str) -> Vec<Branch> {
    let mut branches = Vec::new();
    for record_text in text.split('\0') {
        let line = record_text.trim_start_matches(['\n', '\r']);
        if line.is_empty() {
            continue;
        }
        let Some(record) = parse_record(line) else { continue };
        if let Some(branch) = branch_of(&record) {
            branches.push(branch);
        }
    }
    sort_branches(&mut branches);
    branches
}

/// Splits one line of `for-each-ref` into its fields, or returns `None` when it does not hold all of them.
///
/// The subject can hold the field separator, so the fixed fields before it are split from the left and the three fixed fields after it from the right.
fn parse_record(line: &str) -> Option<RefRecord<'_>> {
    let mut fields = line.splitn(6, FIELD_SEPARATOR);
    let reference = fields.next()?;
    let commit = fields.next()?;
    let author_name = fields.next()?;
    let author_email = fields.next()?;
    let date = fields.next()?;
    let rest = fields.next()?;
    let mut tail = rest.rsplitn(4, FIELD_SEPARATOR);
    let symref = tail.next()?;
    let track = tail.next()?;
    let upstream = tail.next()?;
    let subject = tail.next()?;
    Some(RefRecord { reference, commit, author_name, author_email, date, subject, upstream, track, symref })
}

/// Returns the branch that `record` describes, or `None` when it is not a local or remote branch, or is a symbolic reference such as `origin/HEAD`.
fn branch_of(record: &RefRecord<'_>) -> Option<Branch> {
    if !record.symref.is_empty() {
        return None;
    }
    let (name, is_remote) =
        if let Some(name) = record.reference.strip_prefix("refs/heads/") { (name, false) } else { (record.reference.strip_prefix("refs/remotes/")?, true) };
    let follows = (!record.upstream.is_empty())
        .then(|| record.upstream.strip_prefix("refs/remotes/").unwrap_or(record.upstream).to_owned())
        .filter(|_| !record.track.contains("gone"));
    let (outgoing, incoming) = track_counts(record.upstream, record.track);
    let author = author_text(record.author_name, record.author_email);
    let message = first_line(record.subject);
    Some(Branch {
        name: name.to_owned(),
        is_remote,
        commit_id: record.commit.to_owned(),
        date: iso_date_text(record.date),
        author,
        message,
        follows: follows.filter(|_| !is_remote),
        outgoing: (!is_remote).then_some(outgoing).flatten(),
        incoming: (!is_remote).then_some(incoming).flatten(),
    })
}

/// Returns the name and e-mail address of an author as the tooltip shows them.
fn author_text(name: &str, email: &str) -> String {
    let name = name.trim();
    let email = email.trim();
    match (name.is_empty(), email.is_empty()) {
        (true, true) => String::new(),
        (true, false) => format!("<{email}>"),
        (false, true) => name.to_owned(),
        (false, false) => format!("{name} <{email}>"),
    }
}

/// Returns the first line of `text`, without carriage returns at its end.
fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().trim_end_matches('\r').to_owned()
}

/// Returns how far a branch is from its upstream as Git prints it in `track`: `[ahead 1, behind 2]`, `[ahead 1]`, `[behind 2]` or empty. Returns `None`
/// for both when there is no upstream or it is gone.
fn track_counts(upstream: &str, track: &str) -> (Option<u64>, Option<u64>) {
    if upstream.is_empty() || track.contains("gone") {
        return (None, None);
    }
    let number_before = |word: &str| {
        let start = track.find(word).map(|found| found.saturating_add(word.len()))?;
        let digits: String = track.get(start..)?.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok()
    };
    (Some(number_before("ahead ").unwrap_or(0)), Some(number_before("behind ").unwrap_or(0)))
}

/// One commit that `git log` printed for the graph of which branch has which commits only.
struct LoggedCommit {
    /// The whole id of the commit.
    id: String,
    /// The whole ids of its parents.
    parents: Vec<String>,
    /// The first line of its message.
    message: String,
}

/// Returns the branches' commits that are on one local branch only, from the output of `git log` with [`LOG_FORMAT`] (GITBRANCH-052).
///
/// A commit belongs to one branch only when no other local branch and no remote branch can reach it. The output of `git log` must be in topological order,
/// children before their parents, as `--topo-order` prints them.
pub(crate) fn unique_commits(branches: &[Branch], log: &str) -> BTreeMap<String, UniqueCommits> {
    let local: Vec<&Branch> = branches.iter().filter(|branch| !branch.is_remote).collect();
    if local.is_empty() {
        return BTreeMap::new();
    }
    let refs: Vec<&Branch> = branches.iter().collect();
    let commits = parse_log(log);
    let ids: HashMap<&str, usize> = commits.iter().enumerate().map(|(index, commit)| (commit.id.as_str(), index)).collect();
    let mut owners: Vec<Owner> = vec![Owner::None; commits.len()];
    for (ref_index, branch) in refs.iter().enumerate() {
        if let Some(&index) = ids.get(branch.commit_id.as_str())
            && let Some(owner) = owners.get_mut(index)
        {
            *owner = owner.merge(Owner::Single(ref_index));
        }
    }
    for (index, commit) in commits.iter().enumerate() {
        let Some(owner) = owners.get(index).copied() else { continue };
        for parent in &commit.parents {
            if let Some(&parent_index) = ids.get(parent.as_str())
                && let Some(parent_owner) = owners.get_mut(parent_index)
            {
                *parent_owner = parent_owner.merge(owner);
            }
        }
    }
    let mut unique: BTreeMap<String, UniqueCommits> = BTreeMap::new();
    for &branch in &local {
        unique.insert(branch.name.clone(), UniqueCommits { count: 0, newest: Vec::new() });
    }
    for (index, commit) in commits.iter().enumerate() {
        let Some(Owner::Single(ref_index)) = owners.get(index).copied() else { continue };
        let Some(branch) = refs.get(ref_index).filter(|branch| !branch.is_remote) else { continue };
        if let Some(entry) = unique.get_mut(&branch.name) {
            entry.count = entry.count.saturating_add(1);
            if entry.newest.len() < 5 {
                entry.newest.push(BranchCommit { id: commit.id.clone(), message: commit.message.clone() });
            }
        }
    }
    unique
}

/// Which reference reaches a commit: none yet, exactly one, or several.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    /// No reference reaches it yet.
    None,
    /// Only the reference with this index reaches it.
    Single(usize),
    /// Several references reach it.
    Multiple,
}

impl Owner {
    /// Returns the owner after `other` also reaches the commit.
    fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::None, owner) | (owner, Self::None) => owner,
            (Self::Single(one), Self::Single(other)) if one == other => Self::Single(one),
            (Self::Single(_) | Self::Multiple, Self::Single(_) | Self::Multiple) => Self::Multiple,
        }
    }
}

/// The fields that `git log` prints for [`unique_commits`], separated by [`FIELD_SEPARATOR`], with commits separated by a zero byte.
pub(crate) const LOG_FORMAT: &str = "--format=%H%x1F%P%x1F%s";

/// Reads the commits from what `git log -z` printed with [`LOG_FORMAT`].
fn parse_log(log: &str) -> Vec<LoggedCommit> {
    log.split('\0')
        .filter(|record| !record.is_empty())
        .filter_map(|record| {
            let mut fields = record.splitn(3, FIELD_SEPARATOR);
            let id = fields.next()?.to_owned();
            let parents = fields.next()?.split_whitespace().map(str::to_owned).collect();
            let message = first_line(fields.next().unwrap_or_default());
            Some(LoggedCommit { id, parents, message })
        })
        .collect()
}

#[cfg(test)]
#[path = "../tests/unit/branch_list.rs"]
mod tests;
