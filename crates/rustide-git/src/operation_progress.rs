//! The [`OperationProgress`] type and how Git's progress lines are read (GITBASE-031).

/// What Git reports about the operation that runs, for the status bar and the state of the repository (GITBASE-031, GITBASE-081).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationProgress {
    /// What goes on, as a sentence without its end, such as `Fetching from origin`.
    pub activity: String,
    /// How far Git says it has got, from 0 to 100, or `None` while it has not said.
    pub percent: Option<u8>,
    /// Whether the operation can be stopped right now (GITBASE-032).
    pub is_cancellable: bool,
}

impl OperationProgress {
    /// Returns the text that the status bar and the message bar show, such as `Fetching from origin: 45%` or `Fetching from origin...`.
    pub fn text(&self) -> String {
        match self.percent {
            Some(percent) => format!("{}: {percent}%", self.activity),
            None => format!("{}...", self.activity),
        }
    }
}

/// Returns the last percentage that `line`, a line or a part of a line that Git wrote to its progress output, reports, from 0 to 100.
pub(crate) fn progress_percent(line: &str) -> Option<u8> {
    let characters: Vec<char> = line.chars().collect();
    let percent_at = characters.iter().rposition(|character| *character == '%')?;
    let mut start = percent_at;
    while start > 0 && characters.get(start.saturating_sub(1)).is_some_and(char::is_ascii_digit) {
        start = start.saturating_sub(1);
    }
    let digits: String = characters.get(start..percent_at)?.iter().collect();
    let number: u16 = digits.parse().ok()?;
    Some(u8::try_from(number.min(100)).unwrap_or(100))
}

#[cfg(test)]
#[path = "../tests/unit/operation_progress.rs"]
mod tests;
