//! The [`OptionsChoice`] type.

/// One entry of the list of a setting on a page of the options window: a value of the setting, and what the list shows for it (OPTIONS-041, OPTENV-024).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionsChoice {
    /// The value as the settings file has it.
    pub value: &'static str,
    /// What the list shows for it.
    pub name: &'static str,
}
