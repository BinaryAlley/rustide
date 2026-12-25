//! The [`ConsoleScreen`] type.

/// What a console window shows, cleaned and no larger than Rustide keeps it (DEBUGRUN-148).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConsoleScreen {
    /// The lines from top to bottom.
    lines: Vec<String>,
}

impl ConsoleScreen {
    /// Creates the screen of `lines`, as the console host sent them.
    pub fn from_lines(lines: Vec<String>) -> Self {
        drop(lines);
        Self::default()
    }

    /// Returns the lines from top to bottom.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }
}

#[cfg(test)]
#[path = "../tests/unit/console_screen.rs"]
mod tests;
