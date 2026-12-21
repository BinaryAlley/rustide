//! The questions before checking out a commit, reverting, resetting, cherry-picking, squashing commits and deleting a tag (GITBRANCH-033, GITHISTORY-060 to
//! GITHISTORY-064, GITBASE-060, GITBASE-061).

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

use gpui::{App, SharedString};
use rustide_commands::{CommandError, CommandId, CommandOrigin};
use rustide_user_interface::{DISCARD_UNSAVED_WORK, Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService};

use crate::{COMMIT, HistoryCommit, RefsReading, RepositorySnapshot, ResetMode};

/// The identifier of the question before checking out a commit or a tag without a branch (GITBRANCH-033).
pub(crate) const CHECKOUT_COMMIT_KIND: &str = "git.checkout-commit";

/// The identifier of the question before reverting a commit (GITHISTORY-060).
pub(crate) const REVERT_COMMIT_KIND: &str = "git.revert-commit";

/// The identifier of the question before resetting a branch and keeping the changes (GITHISTORY-061).
pub(crate) const RESET_KEEP_KIND: &str = "git.reset-keep-changes";

/// The identifier of the question before resetting a branch and deleting the changes (GITHISTORY-061).
pub(crate) const RESET_DELETE_KIND: &str = "git.reset-delete-changes";

/// The identifier of the question before cherry-picking a commit (GITHISTORY-060).
pub(crate) const CHERRY_PICK_KIND: &str = "git.cherry-pick-commit";

/// The identifier of the question before squashing commits (GITHISTORY-062).
pub(crate) const SQUASH_COMMITS_KIND: &str = "git.squash-commits";

/// The identifier of the question before deleting a tag (GITHISTORY-064).
pub(crate) const DELETE_TAG_KIND: &str = "git.delete-tag";

/// The answer that checks the commit out without a branch. For an agent it needs Discard Unsaved Work (GITBASE-087).
const CHECKOUT: QuestionAnswer = QuestionAnswer { id: "checkout", permissions: &[&DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };

/// The answer that reverts the commit. For an agent it needs Commit (GITBASE-087).
const REVERT: QuestionAnswer = QuestionAnswer { id: "revert", permissions: &[&COMMIT], is_default: true, is_way_out: false };

/// The answer that resets the branch and keeps the changes (GITBASE-087).
const RESET_KEEP: QuestionAnswer = QuestionAnswer { id: "reset", permissions: &[&COMMIT], is_default: true, is_way_out: false };

/// The answer that resets the branch and deletes the changes (GITBASE-087).
const RESET_DELETE: QuestionAnswer = QuestionAnswer { id: "reset", permissions: &[&COMMIT, &DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };

/// The answer that cherry-picks the commit (GITBASE-087).
const CHERRY_PICK: QuestionAnswer = QuestionAnswer { id: "cherry-pick", permissions: &[&COMMIT], is_default: true, is_way_out: false };

/// The answer that squashes the commits (GITBASE-087).
const SQUASH: QuestionAnswer = QuestionAnswer { id: "squash", permissions: &[&COMMIT], is_default: false, is_way_out: false };

/// The answer that deletes the tag (GITBASE-087).
const DELETE_TAG: QuestionAnswer = QuestionAnswer { id: "delete", permissions: &[&COMMIT], is_default: false, is_way_out: false };

/// The answer that starts nothing (QUESTION-021).
const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: true, is_way_out: true };

/// The answer that starts nothing when the other answer is the default.
const CANCEL_NOT_DEFAULT: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true };

/// The question before checking out a commit or a tag without a branch (GITBRANCH-033).
const CHECKOUT_COMMIT: QuestionKind = QuestionKind {
    id: CHECKOUT_COMMIT_KIND,
    description: "Whether a commit or tag is checked out, which leaves the repository without a current branch.",
    answers: &[CHECKOUT, CANCEL],
    user_only: None,
};

/// The question before reverting a commit (GITHISTORY-060).
const REVERT_COMMIT: QuestionKind = QuestionKind {
    id: REVERT_COMMIT_KIND,
    description: "Whether a commit is reverted by a new commit that undoes it.",
    answers: &[REVERT, CANCEL_NOT_DEFAULT],
    user_only: None,
};

/// The question before resetting a branch and keeping the changes (GITHISTORY-061).
const RESET_KEEP_QUESTION: QuestionKind = QuestionKind {
    id: RESET_KEEP_KIND,
    description: "Whether the current branch is moved to a commit, keeping the changes in the files.",
    answers: &[RESET_KEEP, CANCEL_NOT_DEFAULT],
    user_only: None,
};

/// The question before resetting a branch and deleting the changes (GITHISTORY-061).
const RESET_DELETE_QUESTION: QuestionKind = QuestionKind {
    id: RESET_DELETE_KIND,
    description: "Whether the current branch is moved to a commit and all files are put back to it, which loses uncommitted changes.",
    answers: &[RESET_DELETE, CANCEL],
    user_only: None,
};

/// The question before cherry-picking a commit (GITHISTORY-060).
const CHERRY_PICK_QUESTION: QuestionKind = QuestionKind {
    id: CHERRY_PICK_KIND,
    description: "Whether a commit is copied onto the current branch.",
    answers: &[CHERRY_PICK, CANCEL_NOT_DEFAULT],
    user_only: None,
};

/// The question before squashing commits (GITHISTORY-062).
const SQUASH_COMMITS: QuestionKind = QuestionKind {
    id: SQUASH_COMMITS_KIND,
    description: "Whether several commits are joined into one new commit, which replaces them on the branch.",
    answers: &[SQUASH, CANCEL],
    user_only: None,
};

/// The question before deleting a tag (GITHISTORY-064).
const DELETE_TAG_QUESTION: QuestionKind =
    QuestionKind { id: DELETE_TAG_KIND, description: "Whether a tag is deleted from this repository.", answers: &[DELETE_TAG, CANCEL], user_only: None };

/// Registers the questions of this file.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_history_questions(app: &mut App) -> Result<(), CommandError> {
    [CHECKOUT_COMMIT, REVERT_COMMIT, RESET_KEEP_QUESTION, RESET_DELETE_QUESTION, CHERRY_PICK_QUESTION, SQUASH_COMMITS, DELETE_TAG_QUESTION]
        .into_iter()
        .try_for_each(|kind| QuestionService::register(app, kind).map_err(|_| CommandError::DuplicateId { id: CommandId::new(kind.id) }))
}

/// Returns the short form of `commit`, of eight characters (GITCHANGES-020).
pub(crate) fn short_id(commit: &str) -> String {
    commit.chars().take(8).collect()
}

/// What the question before resetting a branch names, and what a question that was answered must still find (GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResetFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The branch that is checked out, if one is.
    pub(crate) branch: Option<String>,
    /// The commit that the branch was at when the question was asked, or `None` before any commit is made.
    pub(crate) head: Option<String>,
    /// The commit the branch moves to.
    pub(crate) commit: String,
    /// What happens to the changes in the files.
    pub(crate) mode: ResetMode,
    /// The commits that are taken off the branch.
    pub(crate) count: u64,
    /// The changed files that "Delete Changes" loses.
    pub(crate) changed_files: u64,
    /// Whether the commits that are taken off the branch are already on the server.
    pub(crate) on_server: bool,
}

/// What the question before squashing commits names, and what a question that was answered must still find (GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SquashFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The commits, oldest first.
    pub(crate) commits: Vec<String>,
    /// The message of the new commit.
    pub(crate) message: String,
    /// Whether some of the commits are already on the server (GITBRANCH-062).
    pub(crate) on_server: bool,
}

/// Returns the question before checking out `commit` without a branch (GITBRANCH-033).
pub(crate) fn checkout_commit_question(commit: &str, origin: CommandOrigin) -> Question {
    let short = short_id(commit);
    Question {
        kind: CHECKOUT_COMMIT_KIND,
        origin,
        title: "Checkout Commit".into(),
        text: format!(
            "The commit {short} will be checked out instead of a branch. Commits that you make there belong to no branch until you make one for them."
        )
        .into(),
        items: vec![QuestionItem::new(SharedString::from(short))],
        note: None,
        labels: vec![(CHECKOUT.id, "Checkout".into()), (CANCEL.id, "Cancel".into())],
    }
}

/// Returns the question before reverting `commit` (GITHISTORY-060).
pub(crate) fn revert_commit_question(commit: &str, message: Option<&str>, origin: CommandOrigin) -> Question {
    let short = short_id(commit);
    let items = vec![commit_item(&short, message)];
    Question {
        kind: REVERT_COMMIT_KIND,
        origin,
        title: "Revert Commit".into(),
        text: format!("A new commit will be made that undoes the changes of {short}.").into(),
        items,
        note: None,
        labels: vec![(REVERT.id, "Revert".into()), (CANCEL_NOT_DEFAULT.id, "Cancel".into())],
    }
}

/// Returns the question before cherry-picking `commit` (GITHISTORY-060).
pub(crate) fn cherry_pick_question(commit: &str, message: Option<&str>, origin: CommandOrigin) -> Question {
    let short = short_id(commit);
    let items = vec![commit_item(&short, message)];
    Question {
        kind: CHERRY_PICK_KIND,
        origin,
        title: "Cherry-Pick Commit".into(),
        text: format!("The changes of {short} will be copied onto the current branch as a new commit.").into(),
        items,
        note: None,
        labels: vec![(CHERRY_PICK.id, "Cherry-Pick".into()), (CANCEL_NOT_DEFAULT.id, "Cancel".into())],
    }
}

/// Returns the question before resetting the branch of `snapshot` as `facts` says (GITHISTORY-061, GITBASE-060).
pub(crate) fn reset_question(snapshot: &RepositorySnapshot, facts: &ResetFacts, origin: CommandOrigin) -> Question {
    let branch = facts.branch.clone().unwrap_or_else(|| short_id(snapshot.commit.as_deref().unwrap_or_default()));
    let short = short_id(&facts.commit);
    let commits_word = if facts.count == 1 { "commit" } else { "commits" };
    let on_server = if facts.on_server {
        if facts.count == 1 { " That commit is already on the server." } else { " Those commits are already on the server." }
    } else {
        ""
    };
    let (kind, title, text, note, action_label) = match facts.mode {
        ResetMode::KeepChanges => (
            RESET_KEEP_KIND,
            "Reset Branch",
            format!("Branch {branch} will be moved to {short}, taking {} {commits_word} off it. The files stay as they are.{on_server}", facts.count),
            None,
            "Reset and Keep Changes",
        ),
        ResetMode::DeleteChanges => {
            let files = match facts.changed_files {
                0 => String::new(),
                1 => " One changed file will be lost.".to_owned(),
                count => format!(" {count} changed files will be lost."),
            };
            let note = "Uncommitted changes that are deleted cannot be brought back with Undo.".to_owned();
            (
                RESET_DELETE_KIND,
                "Reset Branch",
                format!(
                    "Branch {branch} will be moved to {short}, taking {} {commits_word} off it, and all files will be put back to that commit.{files}{on_server}",
                    facts.count
                ),
                Some(note),
                "Reset and Delete Changes",
            )
        }
    };
    Question {
        kind,
        origin,
        title: title.into(),
        text: text.into(),
        items: vec![QuestionItem::new(SharedString::from(short))],
        note: note.map(Into::into),
        labels: vec![("reset", action_label.into()), (CANCEL.id, "Cancel".into())],
    }
}

/// Returns the question before squashing the commits of `facts` (GITHISTORY-062, GITBRANCH-062).
pub(crate) fn squash_question(_snapshot: &RepositorySnapshot, facts: &SquashFacts, origin: CommandOrigin) -> Question {
    let on_server = if facts.on_server {
        " Some of these commits are already on the server. They will be replaced by new ones, others may still have the old ones, and pushing then needs force."
    } else {
        ""
    };
    let items: Vec<QuestionItem> = facts.commits.iter().map(|commit| QuestionItem::new(SharedString::from(short_id(commit)))).collect();
    Question {
        kind: SQUASH_COMMITS_KIND,
        origin,
        title: "Squash Commits".into(),
        text: format!("The commits will be joined into one new commit with your message, which takes their place on the branch.{on_server}").into(),
        items,
        note: None,
        labels: vec![(SQUASH.id, "Squash".into()), (CANCEL.id, "Cancel".into())],
    }
}

/// Returns the question before deleting the tag `tag` (GITHISTORY-064).
pub(crate) fn delete_tag_question(tag: &str, origin: CommandOrigin) -> Question {
    Question {
        kind: DELETE_TAG_KIND,
        origin,
        title: "Delete Tag".into(),
        text: format!("The tag {tag} will be deleted. A tag that is on the server stays there.").into(),
        items: vec![QuestionItem::new(SharedString::from(tag.to_owned()))],
        note: None,
        labels: vec![(DELETE_TAG.id, "Delete".into()), (CANCEL.id, "Cancel".into())],
    }
}

/// Returns the item that stands for the commit `short`, with its first message line `message` when that is known.
fn commit_item(short: &str, message: Option<&str>) -> QuestionItem {
    let item = QuestionItem::new(SharedString::from(short.to_owned()));
    match message.filter(|message| !message.is_empty()) {
        Some(message) => item.with_detail(message.to_owned()),
        None => item,
    }
}

/// Returns whether `revision` looks like the whole or a short id of a commit.
pub(crate) fn looks_like_commit_id(revision: &str) -> bool {
    let text = revision.trim();
    (4..=64).contains(&text.len()) && text.chars().all(|character| character.is_ascii_hexdigit())
}

/// Returns whether `given` names the whole commit id `full`, or a short id of at least four characters.
pub(crate) fn is_commit_id_or_prefix(full: &str, given: &str) -> bool {
    let given = given.trim();
    if given.is_empty() {
        return false;
    }
    if full.eq_ignore_ascii_case(given) {
        return true;
    }
    looks_like_commit_id(given) && full.len() >= given.len() && full.get(..given.len()).is_some_and(|start| start.eq_ignore_ascii_case(given))
}

/// What the Git Repository window last told the service it has read of the references and history, for checks before a question
/// (GITHISTORY-061, GITHISTORY-062).
#[derive(Debug, Clone)]
pub(crate) struct KnownHistory {
    /// The top folder whose commits were read.
    pub(crate) top_folder: Option<PathBuf>,
    /// The references that were read for the history shown.
    pub(crate) source_refs: Vec<String>,
    /// The path whose history alone was read, for a file or folder (GITCHANGES-083).
    pub(crate) source_path: Option<String>,
    /// Whether merges were shown as single commits (GITHISTORY-020).
    pub(crate) is_first_parent_only: bool,
    /// Whether more commits exist than were read so far.
    pub(crate) has_more: bool,
    /// The branches and tags last read.
    pub(crate) refs: Option<Arc<RefsReading>>,
    /// The commits read so far, newest first.
    pub(crate) commits: Vec<HistoryCommit>,
}

impl KnownHistory {
    /// Returns whether the loaded history is the current branch's history of `snapshot`, read without a file filter or first-parent only.
    pub(crate) fn covers_current_branch(&self, snapshot: &RepositorySnapshot) -> bool {
        let is_current = match (&snapshot.branch, &snapshot.commit) {
            (Some(branch), _) => self.source_refs.iter().any(|reference| reference.strip_prefix("refs/heads/") == Some(branch.as_str())),
            (None, Some(commit)) => self.source_refs.iter().any(|reference| reference == commit),
            (None, None) => false,
        };
        is_current && self.top_folder.as_deref() == Some(snapshot.top_folder.as_path()) && self.source_path.is_none() && !self.is_first_parent_only
    }

    /// Returns whether the loaded history is the current branch's and every commit of it was read.
    pub(crate) fn is_complete_for(&self, snapshot: &RepositorySnapshot) -> bool {
        let has_head = snapshot.commit.as_deref().is_some_and(|head| self.commits.iter().any(|commit| commit.id == head));
        self.covers_current_branch(snapshot) && !self.has_more && has_head
    }

    /// Returns the whole id of the commit that `revision` names among the references and commits that were read (GITHISTORY-061, GITHISTORY-062).
    pub(crate) fn resolve(&self, snapshot: &RepositorySnapshot, revision: &str) -> Option<String> {
        let revision = revision.trim();
        if revision.is_empty() || self.top_folder.as_deref() != Some(snapshot.top_folder.as_path()) {
            return None;
        }
        if revision == "HEAD" || snapshot.branch.as_deref() == Some(revision) || snapshot.commit.as_deref() == Some(revision) {
            return snapshot.commit.clone();
        }
        if let Some(named) = self.refs.as_deref().and_then(|refs| Self::resolve_reference(refs, revision)) {
            return Some(named);
        }
        let mut candidates: Vec<&str> = Vec::new();
        candidates.extend(snapshot.commit.as_deref());
        candidates.extend(self.commits.iter().map(|commit| commit.id.as_str()));
        if let Some(refs) = self.refs.as_deref() {
            candidates.extend(refs.branches.iter().map(|branch| branch.commit.as_str()));
            candidates.extend(refs.tags.iter().map(|tag| tag.commit.as_str()));
        }
        if let Some(exact) = candidates.iter().copied().find(|id| *id == revision) {
            return Some(exact.to_owned());
        }
        if !looks_like_commit_id(revision) {
            return None;
        }
        let mut found: Option<&str> = None;
        for id in candidates {
            let is_match = id.len() >= revision.len() && id.get(..revision.len()).is_some_and(|start| start.eq_ignore_ascii_case(revision));
            if !is_match {
                continue;
            }
            match found {
                None => found = Some(id),
                Some(known) if known != id => return None,
                Some(_) => {}
            }
        }
        found.map(str::to_owned)
    }

    /// Returns how many commits `head` has that `target` does not, when the loaded history tells it (GITHISTORY-061).
    pub(crate) fn count_between(&self, snapshot: &RepositorySnapshot, target: &str, head: &str) -> Option<u64> {
        if !self.covers_current_branch(snapshot) || snapshot.commit.as_deref() != Some(head) {
            return None;
        }
        let known = self.commit_map();
        let head_id = *known.get_key_value(head)?.0;
        if !known.contains_key(target) {
            return None;
        }
        let count = self.count_above(&known, head_id, target)?;
        u64::try_from(count).ok()
    }

    /// Returns why the commits `commits`, oldest first, cannot be squashed, when the loaded history tells it (GITHISTORY-062).
    pub(crate) fn squash_problem(&self, snapshot: &RepositorySnapshot, commits: &[String]) -> Option<String> {
        if !self.covers_current_branch(snapshot) {
            return None;
        }
        let known = self.commit_map();
        if !commits.iter().all(|commit| known.contains_key(commit.as_str())) {
            return None;
        }
        let newest = commits.last()?;
        if snapshot.commit.as_deref() != Some(newest.as_str()) {
            return Some("The commits to squash have to end at the newest commit of the branch.".to_owned());
        }
        for pair in commits.windows(2) {
            let [older, newer] = pair else { continue };
            let newer_commit = known.get(newer.as_str())?;
            if newer_commit.parents.first().map(String::as_str) != Some(older.as_str()) {
                return Some("The commits to squash have to follow each other, from the oldest to the newest.".to_owned());
            }
        }
        let oldest = commits.first()?;
        let oldest_commit = known.get(oldest.as_str())?;
        if oldest_commit.parents.is_empty() {
            return Some("The oldest commit to squash has no parent, so the commits cannot be squashed into one.".to_owned());
        }
        None
    }

    /// Returns the whole id that `revision` names as a reference, when it names one.
    fn resolve_reference(refs: &RefsReading, revision: &str) -> Option<String> {
        if let Some(branch) = refs.branch(revision) {
            return Some(branch.commit.clone());
        }
        if let Some(tag) = refs.tag(revision) {
            return Some(tag.commit.clone());
        }
        if let Some(name) = revision.strip_prefix("refs/heads/") {
            return refs.branch(name).filter(|branch| !branch.is_remote).map(|branch| branch.commit.clone());
        }
        if let Some(name) = revision.strip_prefix("refs/remotes/") {
            return refs.branch(name).filter(|branch| branch.is_remote).map(|branch| branch.commit.clone());
        }
        revision.strip_prefix("refs/tags/").and_then(|name| refs.tag(name)).map(|tag| tag.commit.clone())
    }

    /// Returns the commits that were read, by their whole id.
    fn commit_map(&self) -> HashMap<&str, &HistoryCommit> {
        self.commits.iter().map(|commit| (commit.id.as_str(), commit)).collect()
    }

    /// Returns how many commits `start` reaches that `target` does not, or `None` when the history was cut off before that could be told
    /// (GITHISTORY-061).
    fn count_above<'known>(&'known self, known: &HashMap<&'known str, &'known HistoryCommit>, start: &'known str, target: &str) -> Option<usize> {
        let mut seen: HashSet<&'known str> = HashSet::new();
        let mut pending = vec![start];
        let mut count = 0_usize;
        while let Some(current) = pending.pop() {
            if current == target || !seen.insert(current) {
                continue;
            }
            let commit = known.get(current)?;
            count = count.saturating_add(1);
            for parent in &commit.parents {
                if let Some((parent_id, _)) = known.get_key_value(parent.as_str()) {
                    pending.push(*parent_id);
                } else if self.has_more {
                    return None;
                }
            }
        }
        Some(count)
    }
}
