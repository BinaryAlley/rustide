//! The [`UnfinishedOutput`] type.

use std::mem;

use rustide_debug_adapter::OutputCategory;

/// How many characters without a line end are held at most, so that a program that never ends a line is seen while it runs (DEBUGRUN-006).
const HELD_CHARACTER_LIMIT: usize = 65_536;

/// What a debugged program has written since its last line end, each category by itself, until it is handed on (DEBUGRUN-006).
///
/// Of a piece of text only the piece itself is looked through, never what is held already, so a flood of pieces costs as much as their length.
#[derive(Debug, Default)]
pub(crate) struct UnfinishedOutput {
    /// What is held of each category that has written, in the order in which they first wrote.
    held: Vec<HeldText>,
}

/// What is held of one category.
#[derive(Debug)]
struct HeldText {
    /// The category.
    category: OutputCategory,
    /// The text, which has no line end.
    text: String,
    /// How many characters it has.
    character_count: usize,
}

impl UnfinishedOutput {
    /// Takes `text`, which was written in `category`, and returns what is to be handed on now: the lines that have ended, or everything when the limit is
    /// reached.
    pub(crate) fn take(&mut self, category: OutputCategory, text: &str) -> Option<String> {
        let index = self.held.iter().position(|held| held.category == category).unwrap_or_else(|| {
            self.held.push(HeldText { category, text: String::new(), character_count: 0 });
            self.held.len().saturating_sub(1)
        });
        let held = self.held.get_mut(index)?;
        let (ended, rest) = text.rfind('\n').map_or(("", text), |line_end| text.split_at(line_end.saturating_add(1)));
        let mut handed_on = String::new();
        if !ended.is_empty() {
            handed_on = held.release();
            handed_on.push_str(ended);
        }
        held.text.push_str(rest);
        held.character_count = held.character_count.saturating_add(rest.chars().count());
        if held.character_count >= HELD_CHARACTER_LIMIT {
            handed_on.push_str(&held.release());
        }
        Some(handed_on).filter(|lines| !lines.is_empty())
    }

    /// Returns whether text of `category` is held.
    pub(crate) fn is_held(&self, category: OutputCategory) -> bool {
        self.held.iter().any(|held| held.category == category && !held.text.is_empty())
    }

    /// Returns the text of `category` that is held, which is held no longer; `None` when there is none.
    pub(crate) fn release(&mut self, category: OutputCategory) -> Option<String> {
        self.held.iter_mut().find(|held| held.category == category).map(HeldText::release).filter(|text| !text.is_empty())
    }

    /// Returns everything that is held, each text with its category, which is held no longer.
    pub(crate) fn release_all(&mut self) -> impl Iterator<Item = (OutputCategory, String)> {
        self.held.drain(..).map(|held| (held.category, held.text)).filter(|(_, text)| !text.is_empty())
    }
}

impl HeldText {
    /// Returns the text, which is held no longer.
    fn release(&mut self) -> String {
        self.character_count = 0;
        mem::take(&mut self.text)
    }
}

#[cfg(test)]
#[path = "../tests/unit/unfinished_output.rs"]
mod tests;
