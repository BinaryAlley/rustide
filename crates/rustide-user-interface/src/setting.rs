//! The [`Setting`] type.

/// A choice of the user that Rustide keeps from one run to the next (ADR 0004), as the feature that owns it declares it: one value, which it registers with
/// [`SettingsRegistry::register`](crate::SettingsRegistry::register) and passes to everything that reads or changes the value. It is a constant, or made once
/// when the program runs if the default depends on the computer, such as on the number of its processors.
///
/// The type of the value says what is allowed, and nothing else checks it. A choice is an enum whose serde names are in kebab-case, as the user writes them in
/// the file. A number with limits is a type of its own that refuses, when it is deserialized, what is outside them, with `#[serde(try_from = "...")]`. What
/// does not deserialize is as if the user had chosen nothing, so the default holds. Agents are told what is allowed by asking the type as well: a choice by its
/// names, a number by its limits, between which it has no gaps.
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
