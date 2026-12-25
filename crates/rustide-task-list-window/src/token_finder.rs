//! The [`TokenFinder`] type: finds the tasks in the comments of a text (TASKLIST-011, TASKLIST-012).

use std::{cmp::Reverse, sync::Arc};

use regex::{Regex, RegexBuilder};
use rustide_editor::StructureProvider;
use rustide_text::{ByteOffset, TextSnapshot};

use crate::{
    task_list::MOST_TASKS,
    task_token::{TaskPriority, TaskTokens},
};

/// The most characters that a description has (TASKLIST-014).
const LONGEST_DESCRIPTION: usize = 1_000;

/// What a description that was cut ends with (TASKLIST-014).
const CUT_MARK: &str = "...";

/// What follows a token in a comment: the end of the line, or a character that is no part of a word (TASKLIST-011). The class is that of
/// [`crate::task_token::is_word_character`].
const END_OF_TOKEN: &str = r"(?:[^\p{Alphabetic}\p{N}_]|$)";

/// A task as it stands in a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoundTask {
    /// The token that it begins with, as the settings name it.
    pub(crate) token: Arc<str>,
    /// The priority of that token.
    pub(crate) priority: TaskPriority,
    /// The text of the comment's line from the token on, as it is written, cut when it is very long (TASKLIST-012, TASKLIST-014).
    pub(crate) description: Arc<str>,
    /// The line of the token, counted from 1.
    pub(crate) line: u32,
    /// The place of the token's first character in its line, counted from 1 in the units of UTF-16, as the Error List counts columns.
    pub(crate) column: u32,
}

/// Finds the comments of a text that begin with one of the tokens.
#[derive(Debug)]
pub(crate) struct TokenFinder {
    /// The tokens that are looked for.
    tokens: TaskTokens,
    /// Which tokens these are, counted up each time the user changes them or how files are read, so that what was found with others can be told apart.
    generation: u64,
    /// The name and the priority of each token, the longest name first: the order of the groups of `at_start`.
    by_group: Vec<(Arc<str>, TaskPriority)>,
    /// Finds a token anywhere in a text, or `None` when the tokens make no pattern.
    anywhere: Option<Regex>,
    /// Finds the token that a line begins with and that ends there, with a group for each token.
    at_start: Option<Regex>,
}

impl TokenFinder {
    /// Creates what finds `tokens`, which are those of `generation`.
    pub(crate) fn new(tokens: &TaskTokens, generation: u64) -> Self {
        let mut by_length: Vec<_> = tokens.tokens().iter().collect();
        // Of two tokens that a line begins with, the longer one counts.
        by_length.sort_by_key(|token| Reverse(token.name.chars().count()));
        let names: Vec<String> = by_length.iter().map(|token| regex::escape(&token.name)).collect();
        let groups: Vec<String> = names.iter().map(|name| format!("({name})")).collect();
        let build = |pattern: String| match RegexBuilder::new(&pattern).case_insensitive(true).build() {
            Ok(regex) => Some(regex),
            Err(error) => {
                tracing::error!(%error, "the tokens of the Task List make no pattern, so no task is found");
                None
            }
        };
        Self {
            tokens: tokens.clone(),
            generation,
            by_group: by_length.iter().map(|token| (Arc::from(&*token.name), token.priority)).collect(),
            anywhere: build(names.join("|")),
            at_start: build(format!("^(?:{}){END_OF_TOKEN}", groups.join("|"))),
        }
    }

    /// Returns the tokens that are looked for.
    pub(crate) const fn tokens(&self) -> &TaskTokens {
        &self.tokens
    }

    /// Returns which tokens these are: a number that is another one for other tokens.
    pub(crate) const fn generation(&self) -> u64 {
        self.generation
    }

    /// Returns whether a token occurs anywhere in `text`, in a comment or not. Only then is the text worth parsing (TASKLIST-024).
    pub(crate) fn may_have_tasks(&self, text: &str) -> bool {
        self.anywhere.as_ref().is_some_and(|anywhere| anywhere.is_match(text))
    }

    /// Returns the tasks of `snapshot` in the order of the text. `provider` is the language of the text, which says where its comments are; a language that
    /// does not say it has no tasks (TASKLIST-010). This parses the whole text, so it is work for the background.
    ///
    /// Finding stops with the first task more than the list keeps, which is enough for the list to know that some are left out (TASKLIST-014).
    pub(crate) fn tasks_in(&self, snapshot: &TextSnapshot, provider: &dyn StructureProvider) -> Vec<FoundTask> {
        let lines = provider.comment_lines(snapshot).unwrap_or_default();
        let found = lines.into_iter().filter_map(|line| self.task_at(snapshot, line.start, snapshot.text_in(line).ok().as_deref()?));
        found.take(MOST_TASKS.saturating_add(1)).collect()
    }

    /// Returns the task that the line of a comment is, which says `said` and begins at `start` of `snapshot`, or `None` when it begins with no token.
    fn task_at(&self, snapshot: &TextSnapshot, start: ByteOffset, said: &str) -> Option<FoundTask> {
        let groups = self.at_start.as_ref()?.captures(said)?;
        let group = groups.iter().skip(1).position(|token| token.is_some())?;
        let (token, priority) = self.by_group.get(group)?;
        let cut = said.char_indices().nth(LONGEST_DESCRIPTION).and_then(|(end, _)| said.get(..end));
        let description = cut.map_or_else(|| Arc::from(said), |kept| Arc::from(format!("{kept}{CUT_MARK}")));
        let place = snapshot.position_of(start);
        let line_start = snapshot.line_start(place.line)?;
        let column = snapshot.utf16_of(start).saturating_sub(snapshot.utf16_of(line_start));
        Some(FoundTask {
            token: Arc::clone(token),
            priority: *priority,
            description,
            line: u32::try_from(place.line.get().saturating_add(1)).unwrap_or(u32::MAX),
            column: u32::try_from(column.saturating_add(1)).unwrap_or(u32::MAX),
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/token_finder.rs"]
mod tests;
