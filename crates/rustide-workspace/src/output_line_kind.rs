//! The [`OutputLineKind`] type.

use crate::Severity;

/// What a line of an output is, which decides its color (OUTCOLOR-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutputLineKind {
    /// Something Rustide says about the work that writes the output, such as that a project's build started.
    BuildMessage,
    /// What a tool says and nothing else is known of. A line without a kind of its own counts as this one.
    BuildText,
    /// An error, or that the work failed.
    Error,
    /// A warning, or that something is missing.
    Warning,
    /// A message that is neither.
    Information,
    /// Whatever the user wants to see in the first of the four colors that stand for nothing in particular.
    FirstCustom,
    /// The same in the second of them.
    SecondCustom,
    /// The same in the third of them.
    ThirdCustom,
    /// The same in the fourth of them.
    FourthCustom,
}

impl OutputLineKind {
    /// Returns the name by which state shows the kind (OUTCOLOR-090).
    pub const fn name(self) -> &'static str {
        match self {
            Self::BuildMessage => "buildMessage",
            Self::BuildText => "buildText",
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Information => "information",
            Self::FirstCustom => "firstCustom",
            Self::SecondCustom => "secondCustom",
            Self::ThirdCustom => "thirdCustom",
            Self::FourthCustom => "fourthCustom",
        }
    }
}

impl From<Severity> for OutputLineKind {
    /// Returns the kind that the lines of a message of `severity` have (OUTCOLOR-003).
    fn from(severity: Severity) -> Self {
        match severity {
            Severity::Error => Self::Error,
            Severity::Warning => Self::Warning,
            Severity::Message => Self::Information,
        }
    }
}
