//! The [`NameOrder`] type.

/// The place of a name among others in the solution tree: that of its characters one after the other, without regard to case, where hyphens at the beginning do
/// not count (SETREE-038). Of two names that are the same without those, the one with fewer comes first, so two names have the same place only when they differ
/// in nothing but case.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NameOrder {
    /// The name in lower case, without the hyphens at its beginning.
    letters: String,
    /// How many hyphens it begins with.
    hyphen_count: usize,
}

impl NameOrder {
    /// Returns the place of `name`.
    pub(crate) fn of(name: &str) -> Self {
        let letters = name.trim_start_matches('-');
        Self { letters: letters.to_lowercase(), hyphen_count: name.len().saturating_sub(letters.len()) }
    }
}

#[cfg(test)]
#[path = "../tests/unit/name_order.rs"]
mod tests;
