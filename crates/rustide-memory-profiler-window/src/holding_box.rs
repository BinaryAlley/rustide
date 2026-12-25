//! The [`HoldingBox`] and [`HoldingStretch`] types.

/// A stretch of the paths that lead from an object to its roots (MEMPROF-056).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum HoldingStretch {
    /// What all paths share, from the object on.
    Shared,
    /// The way at this place, from the end of the shared stretch to its root.
    Way(usize),
}

/// One object in the drawing of What Holds It.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HoldingBox {
    /// The stretch that it is in.
    pub(crate) stretch: HoldingStretch,
    /// Its place there.
    pub(crate) place: usize,
}

impl HoldingStretch {
    /// Returns how commands and states write it.
    pub(crate) fn text(self) -> String {
        match self {
            Self::Shared => "shared".to_owned(),
            Self::Way(place) => format!("way-{}", place.saturating_add(1)),
        }
    }

    /// Returns the stretch that [`Self::text`] writes as `text`.
    pub(crate) fn from_text(text: &str) -> Option<Self> {
        if text == "shared" {
            return Some(Self::Shared);
        }
        let number: usize = text.strip_prefix("way-")?.parse().ok()?;
        number.checked_sub(1).map(Self::Way)
    }
}

impl HoldingBox {
    /// The object itself, whose holders are drawn.
    pub(crate) const SUBJECT: Self = Self { stretch: HoldingStretch::Shared, place: 0 };

    /// Returns how commands and states write it.
    pub(crate) fn text(self) -> String {
        format!("{}-{}", self.stretch.text(), self.place)
    }

    /// Returns the box that [`Self::text`] writes as `text`.
    pub(crate) fn from_text(text: &str) -> Option<Self> {
        let (stretch, place) = text.rsplit_once('-')?;
        Some(Self { stretch: HoldingStretch::from_text(stretch)?, place: place.parse().ok()? })
    }
}

#[cfg(test)]
#[path = "../tests/unit/holding_box.rs"]
mod tests;
