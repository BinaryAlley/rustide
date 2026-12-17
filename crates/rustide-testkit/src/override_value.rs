//! The [`Override`] type.

/// A field of a fixture's overrides: random, or pinned to a value.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Override<T> {
    /// The fixture chooses a random valid value.
    #[default]
    Random,
    /// The fixture uses this value.
    Fixed(T),
}

impl<T> Override<T> {
    /// Returns the pinned value, or the value `generate` returns when the field is random.
    pub fn resolve(self, generate: impl FnOnce() -> T) -> T {
        match self {
            Self::Random => generate(),
            Self::Fixed(value) => value,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/override_value.rs"]
mod tests;
