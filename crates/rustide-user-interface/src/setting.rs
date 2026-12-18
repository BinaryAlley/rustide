//! The [`Setting`] type.

/// A choice of the user that Rustide keeps from one run to the next (ADR 0004), as the feature that owns it declares it: a constant, which it registers with
/// [`SettingsRegistry::register`](crate::SettingsRegistry::register) and passes to everything that reads or changes the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setting<T> {
    /// The name in the settings file: the feature's identifier and the setting's, as in command identifiers. It never changes, because users have it in their
    /// files.
    pub name: &'static str,
    /// The value until the user chooses one.
    pub default: T,
    /// What the setting decides, in a sentence.
    pub description: &'static str,
}
