//! The [`ConsoleScreen`] type.

use crate::{MAXIMUM_SCREEN_LINE_LENGTH, MAXIMUM_SCREEN_LINES};

/// What a console window shows, cleaned and no larger than Rustide keeps it (DEBUGRUN-148).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConsoleScreen {
    /// The lines from top to bottom.
    lines: Vec<String>,
}

impl ConsoleScreen {
    /// Creates the screen of `lines`, as the console host sent them.
    pub fn from_lines(lines: Vec<String>) -> Self {
        let dropped_count = lines.len().saturating_sub(MAXIMUM_SCREEN_LINES);
        let mut lines: Vec<String> = lines.into_iter().skip(dropped_count).map(|line| cleaned(&line)).collect();
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        Self { lines }
    }

    /// Returns the lines from top to bottom.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }
}

/// Returns the first characters of `line` without what could break it or make it read otherwise than it is, and without spaces at its end.
fn cleaned(line: &str) -> String {
    let visible = line.chars().filter(|character| !is_direction_mark(*character));
    let mut text: String = visible.map(|character| if breaks_line(character) { ' ' } else { character }).take(MAXIMUM_SCREEN_LINE_LENGTH).collect();
    text.truncate(text.trim_end_matches(' ').len());
    text
}

/// Returns whether `character` is a control character or separates lines or paragraphs.
const fn breaks_line(character: char) -> bool {
    character.is_control() || matches!(character, '\u{2028}' | '\u{2029}')
}

/// Returns whether `character` changes the direction in which text is read, and shows nothing itself.
const fn is_direction_mark(character: char) -> bool {
    matches!(character, '\u{61C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

#[cfg(test)]
#[path = "../tests/unit/console_screen.rs"]
mod tests;
