//! The [`Stash`] type and what its message, place and age say.

use std::collections::BTreeSet;

use serde_json::{Value, json};

/// How many seconds a minute has, the smallest unit that a stash's age is counted in (GITSTASH-002).
const MINUTE: i64 = 60;
/// How many seconds an hour has.
const HOUR: i64 = 60 * MINUTE;
/// How many seconds a day has.
const DAY: i64 = 24 * HOUR;
/// How many seconds a month has, counted as thirty days.
const MONTH: i64 = 30 * DAY;
/// How many seconds a year has, counted as 365 days.
const YEAR: i64 = 365 * DAY;

/// A stash of the repository, newest first (GITSTASH-002, GITSTASH-030).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stash {
    /// The id of its commit (GITSTASH-025).
    pub id: String,
    /// The reflog subject that Git shows for it, such as `On main: cart rounding`, which `git stash store` takes to restore it (GITSTASH-024).
    pub subject: String,
    /// The message the user gave it, or Git's own description when there was none (GITSTASH-011).
    pub message: String,
    /// The branch it was made on, or empty when Git's description does not name one.
    pub branch: String,
    /// The date it was made, as Git prints it, or empty when it is none (GITBASE-097).
    pub date: String,
    /// The date it was made, in seconds since 1 January 1970 UTC.
    pub timestamp: i64,
    /// Its place in the list, such as `stash@{0}`.
    pub place: String,
    /// The commit it is based on: the first parent of its commit.
    pub base_commit: String,
    /// How many files it changes.
    pub file_count: u64,
}

impl Stash {
    /// Returns the first line of the message, which the details window shows in a larger font (GITSTASH-026).
    pub(crate) fn first_line(&self) -> &str {
        self.message.lines().next().unwrap_or_default()
    }

    /// Returns the dimmer text that follows the message in the row of the Stashes section (GITSTASH-002), such as
    /// ` · feature/cart-total · 2 hours ago`, where `now` is the present moment in seconds since 1 January 1970 UTC.
    pub(crate) fn row_detail(&self, now: i64) -> String {
        let branch = self.branch.trim();
        if self.date.is_empty() {
            return if branch.is_empty() { String::new() } else { format!(" · {branch}") };
        }
        let age = age_text(self.timestamp, now);
        if branch.is_empty() { format!(" · {age}") } else { format!(" · {branch} · {age}") }
    }

    /// Returns the tooltip of its row: the message, the date and the number of files (GITSTASH-002).
    pub(crate) fn tooltip(&self) -> String {
        let date = if self.date.is_empty() { String::new() } else { format!("{}\n", self.date) };
        format!("{}\n{date}{} {}", self.message, self.file_count, files_word(self.file_count))
    }

    /// Returns the stash as the state `git.stashes` shows it (GITSTASH-030).
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "message": self.message,
            "branch": self.branch,
            "date": self.date,
            "fileCount": self.file_count,
            "place": self.place,
            "baseCommit": self.base_commit,
        })
    }
}

/// Returns `file_count` as a phrase with the right word for one or many files.
pub(crate) fn files_word(file_count: u64) -> &'static str {
    if file_count == 1 { "file" } else { "files" }
}

/// Returns the message and the branch that Git's commit message of a stash names (GITSTASH-002, GITSTASH-011).
///
/// Git writes `On <branch>: <message>` when the user gave a message, and `WIP on <branch>: <description>` when it made its own description. A message that
/// was never made by Git stays as it is.
pub(crate) fn stash_message_and_branch(raw: &str) -> (String, String) {
    let raw = raw.trim_end_matches(['\r', '\n']);
    let first_line = raw.lines().next().unwrap_or_default();
    if let Some(rest) = first_line.strip_prefix("WIP on ")
        && let Some((branch, _)) = rest.split_once(": ")
    {
        return (raw.to_owned(), branch.to_owned());
    }
    if let Some(rest) = first_line.strip_prefix("On ")
        && let Some((branch, _)) = rest.split_once(": ")
    {
        let prefix = "On ".len().saturating_add(branch.len()).saturating_add(": ".len());
        return (raw.get(prefix..).unwrap_or(raw).to_owned(), branch.to_owned());
    }
    (raw.to_owned(), String::new())
}

/// Returns how long ago `timestamp` was at `now`, in seconds since 1 January 1970 UTC, as a row shows it (GITSTASH-002).
pub(crate) fn age_text(timestamp: i64, now: i64) -> String {
    let seconds = now.saturating_sub(timestamp).max(0);
    if seconds < MINUTE {
        "just now".to_owned()
    } else if seconds < HOUR {
        ago(seconds / MINUTE, "minute")
    } else if seconds < DAY {
        ago(seconds / HOUR, "hour")
    } else if seconds < MONTH {
        ago(seconds / DAY, "day")
    } else if seconds < YEAR {
        ago(seconds / MONTH, "month")
    } else {
        ago(seconds / YEAR, "year")
    }
}

/// Returns `count` with `unit` in the singular or plural, followed by ` ago`.
fn ago(count: i64, unit: &str) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural} ago")
}

/// Returns how many files a stash puts aside in `snapshot` (GITSTASH-011): all changed files for Stash All, and for Stash All and Keep Staged only the
/// changed files that Git tracks, since new unstaged files stay where they are.
pub(crate) fn stashed_file_count(snapshot: &crate::RepositorySnapshot, keeps_staged: bool) -> u64 {
    use crate::{ChangeKind, ChangeSection};

    let count = if keeps_staged {
        snapshot
            .files
            .iter()
            .filter(|file| match file.section {
                ChangeSection::Staged => true,
                ChangeSection::Changes => file.kind != ChangeKind::Added,
                ChangeSection::Unmerged => false,
            })
            .map(|file| &file.path)
            .collect::<BTreeSet<_>>()
            .len()
    } else {
        snapshot.files.iter().map(|file| &file.path).collect::<BTreeSet<_>>().len()
    };
    u64::try_from(count).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "../tests/unit/stash.rs"]
mod tests;
