//! The [`NavigationPlace`] type.

use std::path::PathBuf;

use rustide_text::TextPosition;

/// The most characters a row shows of a place's line before it is cut and ends with "..." (NAVHIST-012).
const DETAIL_LENGTH: usize = 80;

/// A place the navigation history remembers: a position in a document, or a tool window with the item selected in it
/// (NAVHIST-020, NAVHIST-024).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NavigationPlace {
    /// A caret position in a document.
    Document {
        /// The document's file.
        path: PathBuf,
        /// The position of the caret.
        position: TextPosition,
    },
    /// A tool window that takes part in the history.
    ToolWindow {
        /// The tool window's identifier, such as `solution-explorer`.
        tool_window: &'static str,
        /// What was selected in it, in the tool window's own terms, such as a Solution Explorer node key.
        selected_item: Option<String>,
    },
}

impl NavigationPlace {
    /// Returns the text of the place's row in the history list (NAVHIST-012). For a place in a document, `name` is the
    /// document's name as its tab shows it and `line_text` is the text of the place's line: the row is the name, ": ",
    /// then the rest of the line from the place, from the start of the name the place is in, trimmed and cut at 80
    /// characters, or "Line: " and the line number when that rest is empty. For a tool window, `name` is its title and is the whole row.
    pub fn row_text(&self, name: &str, line_text: &str) -> String {
        let Self::Document { position, .. } = self else { return name.to_owned() };
        let mut start = position.offset_in_line.get().min(line_text.len());
        while !line_text.is_char_boundary(start) {
            start = start.saturating_sub(1);
        }
        if line_text.get(start..).and_then(|rest| rest.chars().next()).is_some_and(is_word_character) {
            while let Some(before) = line_text.get(..start).and_then(|before| before.chars().next_back())
                && is_word_character(before)
            {
                start = start.saturating_sub(before.len_utf8());
            }
        }
        let rest = line_text.get(start..).unwrap_or_default().trim();
        if rest.is_empty() {
            return format!("{name}: Line: {}", position.line.get().saturating_add(1));
        }
        match rest.char_indices().nth(DETAIL_LENGTH) {
            Some((cut, _)) => format!("{name}: {}...", rest.get(..cut).unwrap_or(rest)),
            None => format!("{name}: {rest}"),
        }
    }

    /// Returns whether `self` and `other` are the same place for the history: the same line of the same document, or
    /// the same tool window (NAVHIST-021).
    pub(crate) fn is_same_line_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Document { path, position }, Self::Document { path: other_path, position: other_position }) => {
                path == other_path && position.line == other_position.line
            }
            (Self::ToolWindow { tool_window, .. }, Self::ToolWindow { tool_window: other_tool_window, .. }) => tool_window == other_tool_window,
            (Self::Document { .. }, Self::ToolWindow { .. }) | (Self::ToolWindow { .. }, Self::Document { .. }) => false,
        }
    }

    /// Returns whether `self` and `other` are in the same document or the same tool window.
    pub(crate) fn is_in_same_container_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Document { path, .. }, Self::Document { path: other_path, .. }) => path == other_path,
            (Self::ToolWindow { tool_window, .. }, Self::ToolWindow { tool_window: other_tool_window, .. }) => tool_window == other_tool_window,
            (Self::Document { .. }, Self::ToolWindow { .. }) | (Self::ToolWindow { .. }, Self::Document { .. }) => false,
        }
    }

    /// Returns whether `self` and `other` are near each other: fewer than `distance` lines apart in the same document,
    /// or the same tool window (NAVHIST-020, NAVHIST-021).
    pub(crate) fn is_near(&self, other: &Self, distance: usize) -> bool {
        match (self, other) {
            (Self::Document { path, position }, Self::Document { path: other_path, position: other_position }) => {
                path == other_path && position.line.get().abs_diff(other_position.line.get()) < distance
            }
            (Self::ToolWindow { .. }, Self::ToolWindow { .. })
            | (Self::Document { .. }, Self::ToolWindow { .. })
            | (Self::ToolWindow { .. }, Self::Document { .. }) => self.is_in_same_container_as(other),
        }
    }
}

/// Returns whether `character` is part of a name, which a row's detail never starts inside (NAVHIST-012).
fn is_word_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

#[cfg(test)]
#[path = "../tests/unit/navigation_place.rs"]
mod tests;
