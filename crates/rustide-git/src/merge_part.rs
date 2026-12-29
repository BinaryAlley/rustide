//! The [`MergePart`] type.

use rustide_text::MergeSide;

/// A part of the merge editor that can have the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MergePart {
    /// The incoming text.
    Incoming,
    /// The result.
    Result,
    /// The current text.
    Current,
}

impl MergePart {
    /// Every part, in the order in which they are beside each other.
    pub(crate) const ALL: [Self; 3] = [Self::Incoming, Self::Result, Self::Current];

    /// Returns the name that the state has for it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Incoming => "incoming",
            Self::Result => "result",
            Self::Current => "current",
        }
    }

    /// Returns the side whose text it has, or `None` for the result.
    pub(crate) const fn side(self) -> Option<MergeSide> {
        match self {
            Self::Incoming => Some(MergeSide::Incoming),
            Self::Result => None,
            Self::Current => Some(MergeSide::Current),
        }
    }

    /// Returns that of `values`, which are in the order of [`Self::ALL`], which belongs to it.
    pub(crate) const fn of<Value>(self, values: &[Value; 3]) -> &Value {
        let [incoming, result, current] = values;
        match self {
            Self::Incoming => incoming,
            Self::Result => result,
            Self::Current => current,
        }
    }
}
