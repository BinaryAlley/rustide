//! The [`HoldingSpot`] and [`HoldingDirection`] types.

use crate::holding_box::{HoldingBox, HoldingStretch};

/// What stands behind the name of a stretch in that of the row for the objects that are left out of it.
const LEFT_OUT: &str = "-left-out";

/// What can be selected in the drawing of What Holds It (MEMPROF-069).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HoldingSpot {
    /// An object.
    Object(HoldingBox),
    /// The row in place of the objects that are left out of this stretch.
    LeftOut(HoldingStretch),
}

/// Where an arrow key goes in the drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HoldingDirection {
    /// Towards the object whose holders are drawn.
    Up,
    /// Towards the roots.
    Down,
    /// To the way at the left.
    Left,
    /// To the way at the right.
    Right,
}

impl HoldingSpot {
    /// Returns the stretch that it is in.
    pub(crate) const fn stretch(self) -> HoldingStretch {
        match self {
            Self::Object(place) => place.stretch,
            Self::LeftOut(stretch) => stretch,
        }
    }

    /// Returns how commands and states write it.
    pub(crate) fn text(self) -> String {
        match self {
            Self::Object(place) => place.text(),
            Self::LeftOut(stretch) => format!("{}{LEFT_OUT}", stretch.text()),
        }
    }

    /// Returns the spot that [`Self::text`] writes as `text`.
    pub(crate) fn from_text(text: &str) -> Option<Self> {
        match text.strip_suffix(LEFT_OUT) {
            Some(stretch) => HoldingStretch::from_text(stretch).map(Self::LeftOut),
            None => HoldingBox::from_text(text).map(Self::Object),
        }
    }
}

impl HoldingDirection {
    /// Returns where the key that gpui calls `key` goes, if it is an arrow key.
    pub(crate) fn of_key(key: &str) -> Option<Self> {
        match key {
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/holding_spot.rs"]
mod tests;
