//! The [`Guarded`] type.

use std::fmt;

use crate::ReadingNeeds;

/// A value together with what an AI agent needs to read it, from where it is taken to where it is told (DEBUGRUN-082).
///
/// This is how something that is kept from agents goes through Rustide. Its contract:
///
/// - Whoever takes a value out of something that can be sensitive, such as a text out of the selection of an output, makes it a guarded one there, with the
///   permission that this names ([`Self::new`]). Everything that carries the value on carries the guarded one: a field, a message, the argument of a command.
/// - What is made of it, or tells something of it, is as guarded as it is: [`Self::map`] and [`Self::with_value`] keep the needs, and [`Self::also_needing`]
///   adds those of something else that the outcome depends on, such as the text in which the value was looked for.
/// - A state, a message or an answer tells it only through what asks for whoever reads right now, which the crate of the user interface offers. There is no way
///   to the value that looks like reading a plain one: [`Self::unguarded`] says at the place where it is called that something is done with it which no agent
///   sees, such as drawing it for the person or looking for it.
/// - It is never written to a file and never remembered beyond the run of the program, because nobody could withhold it there. [`Self::into_open`] returns only
///   what everybody may read, which is what can be kept.
///
/// Its form for debugging leaves a guarded value out, so that it does not get into a log.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Guarded<T> {
    /// The value.
    value: T,
    /// What an agent needs to read it.
    needs: ReadingNeeds,
}

impl<T: fmt::Debug> fmt::Debug for Guarded<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = formatter.debug_struct("Guarded");
        if self.needs.is_empty() { shown.field("value", &self.value).finish() } else { shown.field("needs", &self.needs).finish_non_exhaustive() }
    }
}

/// A sentence that stands in the source code is no secret.
impl From<&'static str> for Guarded<String> {
    fn from(text: &'static str) -> Self {
        Self::open(text.to_owned())
    }
}

impl<T> Guarded<T> {
    /// Creates a value that an agent reads only with `needs`.
    pub fn new(value: T, needs: impl Into<ReadingNeeds>) -> Self {
        Self { value, needs: needs.into() }
    }

    /// Creates a value that everybody may read, such as one that somebody has typed.
    pub fn open(value: T) -> Self {
        Self { value, needs: ReadingNeeds::default() }
    }

    /// Returns what an agent needs to read the value.
    pub const fn needs(&self) -> &ReadingNeeds {
        &self.needs
    }

    /// Returns the value for what no agent sees, whoever asks now. What comes of it has to be guarded in the same way.
    pub const fn unguarded(&self) -> &T {
        &self.value
    }

    /// Returns the value if everybody may read it.
    pub fn into_open(self) -> Option<T> {
        self.needs.is_empty().then_some(self.value)
    }

    /// Returns what `change` makes of the value, guarded in the same way.
    pub fn map<U>(self, change: impl FnOnce(T) -> U) -> Guarded<U> {
        Guarded { value: change(self.value), needs: self.needs }
    }

    /// Returns `value`, which was made of this one or tells something of it, guarded in the same way.
    pub fn with_value<U>(&self, value: U) -> Guarded<U> {
        Guarded { value, needs: self.needs.clone() }
    }

    /// Returns the value with `others` as further needs.
    #[must_use]
    pub fn also_needing(self, others: impl Into<ReadingNeeds>) -> Self {
        Self { value: self.value, needs: self.needs.and(others) }
    }
}

#[cfg(test)]
#[path = "../tests/unit/guarded.rs"]
mod tests;
