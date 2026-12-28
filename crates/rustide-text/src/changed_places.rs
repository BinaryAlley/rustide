//! The [`ChangedPlaces`] type.

use std::{ops::Range, sync::Arc};

use crate::{ByteOffset, TextChange};

/// How a text differs from an earlier version of itself: every place that changed by itself, and the one range that covers them all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedPlaces {
    /// The range that covers every change between the two versions, also those that a later one took back.
    pub whole: TextChange,
    /// The places, in order and without touching each other. There are none when later changes took back all that earlier ones did.
    pub places: Arc<[ChangedPlace]>,
}

/// A place where a text differs from an earlier version of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedPlace {
    /// Its bytes in the earlier text.
    pub old: Range<ByteOffset>,
    /// The bytes of what is there in the later text.
    pub new: Range<ByteOffset>,
}

impl From<TextChange> for ChangedPlaces {
    fn from(change: TextChange) -> Self {
        Self { whole: change, places: Arc::from([ChangedPlace { old: change.start..change.old_end, new: change.start..change.new_end }]) }
    }
}
