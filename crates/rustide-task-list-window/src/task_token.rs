//! The [`TaskTokens`] type: the words that begin a task, each with its priority, as the setting `task-list.tokens` holds them (TASKLIST-013, TASKLIST-070).

use std::borrow::Cow;

use rustide_user_interface::Setting;
use serde::{Deserialize, Serialize};

/// The tokens that the user chose (TASKLIST-070). No agent changes them (TASKLIST-066), so the setting is not declared harmless for agents.
pub(crate) const TOKENS_SETTING: Setting<TaskTokens> = Setting {
    name: "task-list.tokens",
    default: TaskTokens::DEFAULT,
    description: "The words that begin a task in a comment, in the order of the options page: a list of entries with name and priority (low, normal or high). A name has 1 to 64 characters without white space and begins and ends with a letter, a digit or an underscore. At most 100 count, of two that differ only in capitals the first, and TODO is always one of them.",
};

/// The most tokens that count (TASKLIST-070).
const MOST_TOKENS: usize = 100;

/// The most characters that the name of a token has (TASKLIST-070).
const LONGEST_NAME: usize = 64;

/// The token that is always there (TASKLIST-070).
const ALWAYS_A_TOKEN: &str = "TODO";

/// How urgent a task is (TASKLIST-012). The order is that of the Priority column: the most urgent first (TASKLIST-031).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum TaskPriority {
    /// More urgent than the others.
    High,
    /// As urgent as most.
    Normal,
    /// Less urgent than the others.
    Low,
}

/// A word that begins a task, with the priority of its tasks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TaskToken {
    /// The word, as the user wrote it. Capitals do not matter where it is looked for (TASKLIST-011).
    pub(crate) name: Cow<'static, str>,
    /// The priority of the tasks that begin with it.
    pub(crate) priority: TaskPriority,
}

/// The tokens, in the order of the options page: only names that can be tokens, none twice, not too many, and TODO among them (TASKLIST-070). A list from
/// the settings file is made so when it is read, so that whatever somebody wrote there by hand counts as far as it can (TASKLIST-067).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<TaskToken>", into = "Vec<TaskToken>")]
pub(crate) struct TaskTokens(Cow<'static, [TaskToken]>);

impl TaskPriority {
    /// Every priority, the most urgent first, which is the order of the list (TASKLIST-030).
    pub(crate) const IN_ORDER: [Self; 3] = [Self::High, Self::Normal, Self::Low];

    /// Returns what the settings file and the states call the priority.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Normal => "normal",
            Self::Low => "low",
        }
    }

    /// Returns what the window calls the priority.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::High => "High",
            Self::Normal => "Normal",
            Self::Low => "Low",
        }
    }

    /// Returns the place of the priority among all, the most urgent first, for sorting by it.
    pub(crate) const fn rank(self) -> u64 {
        match self {
            Self::High => 0,
            Self::Normal => 1,
            Self::Low => 2,
        }
    }
}

impl TaskTokens {
    /// The tokens while the user has chosen none (TASKLIST-013).
    pub(crate) const DEFAULT: Self = Self(Cow::Borrowed(&[
        TaskToken { name: Cow::Borrowed("HACK"), priority: TaskPriority::Normal },
        TaskToken { name: Cow::Borrowed(ALWAYS_A_TOKEN), priority: TaskPriority::Normal },
        TaskToken { name: Cow::Borrowed("UNDONE"), priority: TaskPriority::Normal },
        TaskToken { name: Cow::Borrowed("UnresolvedMergeConflict"), priority: TaskPriority::High },
    ]));

    /// Returns the tokens, in the order of the options page.
    pub(crate) fn tokens(&self) -> &[TaskToken] {
        &self.0
    }
}

impl From<Vec<TaskToken>> for TaskTokens {
    fn from(written: Vec<TaskToken>) -> Self {
        let mut tokens: Vec<TaskToken> = Vec::new();
        for token in written {
            let is_new = !tokens.iter().any(|kept| is_same_name(&kept.name, &token.name));
            if is_new && can_be_token(&token.name) {
                tokens.push(token);
            }
        }
        tokens.truncate(MOST_TOKENS);
        if !tokens.iter().any(|token| is_same_name(&token.name, ALWAYS_A_TOKEN)) {
            tokens.truncate(MOST_TOKENS.saturating_sub(1));
            tokens.push(TaskToken { name: Cow::Borrowed(ALWAYS_A_TOKEN), priority: TaskPriority::Normal });
        }
        Self(Cow::Owned(tokens))
    }
}

impl From<TaskTokens> for Vec<TaskToken> {
    fn from(tokens: TaskTokens) -> Self {
        tokens.0.into_owned()
    }
}

/// Returns whether `character` can be part of a word, so that a token does not end before it (TASKLIST-011).
pub(crate) fn is_word_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Returns whether `name` can be a token: not too long, without white space, and a word at both ends, since a token ends where a word ends.
fn can_be_token(name: &str) -> bool {
    let is_word_at_ends = name.chars().next().is_some_and(is_word_character) && name.chars().next_back().is_some_and(is_word_character);
    is_word_at_ends && name.chars().count() <= LONGEST_NAME && !name.chars().any(char::is_whitespace)
}

/// Returns whether `one` and `other` are the same token, which they are whatever their capitals.
fn is_same_name(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

#[cfg(test)]
#[path = "../tests/unit/task_token.rs"]
mod tests;
