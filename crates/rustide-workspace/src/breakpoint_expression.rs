//! The [`BreakpointExpression`] and [`ExpressionKind`] types.

use crate::BreakpointSettingsError;

/// The most characters of an expression and of a message (BREAKPOINT-080).
const MAXIMUM_LENGTH: usize = 4_096;

/// An expression of the program that decides whether a breakpoint is hit when the program reaches it (BREAKPOINT-081).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakpointExpression {
    /// What has to be so of its value.
    kind: ExpressionKind,
    /// The expression, in the language of the program: one line that is not blank.
    text: String,
}

/// What has to be so of the value of a [`BreakpointExpression`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpressionKind {
    /// It is true.
    IsTrue,
    /// It is another one than the last time, or the first one of the session.
    HasChanged,
}

impl ExpressionKind {
    /// Every kind.
    const ALL: [Self; 2] = [Self::IsTrue, Self::HasChanged];

    /// Returns the name of the kind in the file of the breakpoints, in commands and in the state (BREAKPOINT-087).
    pub const fn name(self) -> &'static str {
        match self {
            Self::IsTrue => "isTrue",
            Self::HasChanged => "hasChanged",
        }
    }

    /// Returns the kind that is called `name`, or `None` when none is.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

impl BreakpointExpression {
    /// Creates the expression `text`, whose value has to be as `kind` says. Whether the program can evaluate it shows only when it is reached.
    ///
    /// # Errors
    ///
    /// Returns what [`check_text`] returns.
    pub fn new(kind: ExpressionKind, text: String) -> Result<Self, BreakpointSettingsError> {
        check_text(&text)?;
        Ok(Self { kind, text })
    }

    /// Returns what has to be so of the value.
    pub const fn kind(&self) -> ExpressionKind {
        self.kind
    }

    /// Returns the expression.
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// Checks that `text` can be an expression or a message (BREAKPOINT-080).
///
/// # Errors
///
/// Returns [`BreakpointSettingsError::Empty`], [`BreakpointSettingsError::TooLong`] or [`BreakpointSettingsError::ControlCharacter`].
pub(crate) fn check_text(text: &str) -> Result<(), BreakpointSettingsError> {
    if text.trim().is_empty() {
        return Err(BreakpointSettingsError::Empty);
    }
    if text.chars().nth(MAXIMUM_LENGTH).is_some() {
        return Err(BreakpointSettingsError::TooLong);
    }
    let is_line_text = |character: char| !character.is_control() && !matches!(character, '\u{2028}' | '\u{2029}');
    if text.chars().all(is_line_text) { Ok(()) } else { Err(BreakpointSettingsError::ControlCharacter) }
}

#[cfg(test)]
#[path = "../tests/unit/breakpoint_expression.rs"]
mod tests;
