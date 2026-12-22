//! The [`OptionsControl`] type.

use crate::{OptionsChoice, allowed_values::AllowedValues};

/// The kind of control that shows a setting on a page of the options window (OPTIONS-041).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OptionsControl {
    /// A check box, for a setting that is on or off.
    CheckBox,
    /// A box for a whole number within the limits of the setting.
    Number,
    /// A drop-down box with a list that has these entries, for a setting with a few values.
    Choice(&'static [OptionsChoice]),
}

impl OptionsControl {
    /// Returns the name of the kind, as agents read it.
    pub(crate) const fn kind(self) -> &'static str {
        match self {
            Self::CheckBox => "check-box",
            Self::Number => "number",
            Self::Choice(_) => "choice",
        }
    }

    /// Returns whether it can show every value that a setting with `allowed` values can have, and no other (OPTENV-024).
    pub(crate) fn fits(self, allowed: &AllowedValues) -> bool {
        match (self, allowed) {
            (Self::CheckBox, AllowedValues::Boolean) | (Self::Number, AllowedValues::Number { .. }) => true,
            (Self::Choice(choices), AllowedValues::Choice(values)) => {
                choices.len() == values.len() && values.iter().all(|value| choices.iter().any(|choice| choice.value == *value))
            }
            (Self::CheckBox | Self::Number | Self::Choice(_), _) => false,
        }
    }
}
