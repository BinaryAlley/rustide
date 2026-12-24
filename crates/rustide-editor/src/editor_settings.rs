//! The [`EditorSettings`] type.

use crate::{ColumnLayout, InvisibleCharacters, LineSpacing};

/// The editor preferences a user can change. Until a settings store exists, every editor uses the defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EditorSettings {
    /// How many columns a tab character spans.
    pub tab_size: usize,
    /// How many columns one indentation level is.
    pub indent_size: usize,
    /// How indentation is written.
    pub indentation: Indentation,
    /// Whether line numbers are shown.
    pub should_show_line_numbers: bool,
    /// Whether regions can be collapsed, with their glyphs shown.
    pub should_show_outlining: bool,
    /// Whether the dashed guides between a block's opening and closing lines are shown.
    pub should_show_structure_guides: bool,
    /// How much higher the rows are than the text needs (LINESPACE-001).
    pub line_spacing: LineSpacing,
    /// Which characters that cannot be seen by themselves are shown.
    pub invisible_characters: InvisibleCharacters,
}

impl EditorSettings {
    /// Returns how many columns each character of a line takes, by which everything in the editor is placed (INVISCHAR-031).
    pub const fn column_layout(&self) -> ColumnLayout {
        ColumnLayout::new(self.tab_size, self.invisible_characters)
    }
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            tab_size: 4,
            indent_size: 4,
            indentation: Indentation::Spaces,
            should_show_line_numbers: true,
            should_show_outlining: true,
            should_show_structure_guides: true,
            line_spacing: LineSpacing::Single,
            invisible_characters: InvisibleCharacters::default(),
        }
    }
}

/// How indentation is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Indentation {
    /// With spaces.
    Spaces,
    /// With tab characters.
    Tabs,
}

impl Indentation {
    /// The number of lines [`Self::detect`] looks at, so opening a large file stays fast.
    const LINES_EXAMINED: usize = 1_000;

    /// Returns how `text` is indented: by what most of its first indented lines start with, or `None` when none of
    /// them is indented.
    pub fn detect(text: &str) -> Option<Self> {
        let (tabs, spaces) = text.lines().take(Self::LINES_EXAMINED).fold((0_usize, 0_usize), |(tabs, spaces), line| match line.chars().next() {
            Some('\t') => (tabs.saturating_add(1), spaces),
            Some(' ') => (tabs, spaces.saturating_add(1)),
            _ => (tabs, spaces),
        });
        if tabs == 0 && spaces == 0 {
            None
        } else if tabs > spaces {
            Some(Self::Tabs)
        } else {
            Some(Self::Spaces)
        }
    }

    /// Returns the short name the bottom bar shows (EDITOR-047).
    pub const fn short_name(self) -> &'static str {
        match self {
            Self::Spaces => "SPC",
            Self::Tabs => "TAB",
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/editor_settings.rs"]
mod tests;
