//! The [`TextByReader`] type.

use std::path::PathBuf;

use rustide_platform::PathDestination;

use crate::FileAccess;

/// A text for a person, with what an AI agent reads in its place when the text tells something that is kept from that agent.
///
/// Each other text has a condition, and an agent reads the first one whose condition holds, or else the text itself. So the one that hides the most comes
/// first. The files are looked at when somebody reads, because the folders of an agent change (MCPOPTIONS-059).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextByReader {
    /// What a person reads.
    text: String,
    /// What agents read in its place, each with its condition.
    others: Vec<(Condition, String)>,
}

/// When an agent reads another text.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Condition {
    /// Always.
    Always,
    /// When it may not use each of these files.
    Unusable(Vec<PathBuf>),
    /// When it may not use what is there, where a path was found to lead.
    UnusablePlace(PathDestination),
}

impl TextByReader {
    /// Creates a text that everybody may read.
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), others: Vec::new() }
    }

    /// Returns the text with `other` in its place for every agent to which nothing that was added before applies.
    #[must_use]
    pub fn or_for_agents(mut self, other: impl Into<String>) -> Self {
        self.others.push((Condition::Always, other.into()));
        self
    }

    /// Returns the text with `other` in its place for an agent that may not use each of `files` and to which nothing that was added before applies.
    #[must_use]
    pub fn or_without(mut self, files: Vec<PathBuf>, other: impl Into<String>) -> Self {
        self.others.push((Condition::Unusable(files), other.into()));
        self
    }

    /// Returns the text with `other` in its place for an agent that may not use what is at `destination`, where a path was found to lead, and to which nothing
    /// that was added before applies. How the path is written does not count.
    #[must_use]
    pub(crate) fn or_without_place(mut self, destination: PathDestination, other: impl Into<String>) -> Self {
        self.others.push((Condition::UnusablePlace(destination), other.into()));
        self
    }

    /// Returns the text with `other` before everything else for an agent that may not use each of `files`.
    #[must_use]
    pub fn first_without(mut self, files: Vec<PathBuf>, other: impl Into<String>) -> Self {
        self.others.insert(0, (Condition::Unusable(files), other.into()));
        self
    }

    /// Returns the text with the sentence `more` behind it, and behind each text that agents read in its place.
    #[must_use]
    pub fn followed_by(mut self, more: &str) -> Self {
        for text in self.others.iter_mut().map(|(_, other)| other).chain([&mut self.text]) {
            text.push(' ');
            text.push_str(more);
        }
        self
    }

    /// Returns what a person reads.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns what whoever has `access` reads.
    pub fn for_reader(&self, access: &FileAccess) -> &str {
        if access.is_unrestricted() {
            return &self.text;
        }
        let applies = |condition: &Condition| match condition {
            Condition::Always => true,
            Condition::Unusable(files) => files.iter().any(|file| access.check(file, None).is_err()),
            Condition::UnusablePlace(destination) => access.check_destination(destination).is_err(),
        };
        self.others.iter().find(|(condition, _)| applies(condition)).map_or(&self.text, |(_, other)| other)
    }

    /// Returns whether everybody reads the same.
    pub(crate) const fn is_for_everybody(&self) -> bool {
        self.others.is_empty()
    }
}

#[cfg(test)]
#[path = "../tests/unit/text_by_reader.rs"]
mod tests;
