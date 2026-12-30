//! The [`FloatingDocument`] type: where a document floats (DOCWELL-067).

use std::fmt;

use rustide_workspace::RememberedFloatingPlace;

use crate::{FloatingBounds, MonitorId, document_groups::DocumentGroupId};

/// The number of the window or the panel that a floating document has. It gets another one when it needs another window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct FloatingDocumentId(pub(crate) u64);

impl fmt::Display for FloatingDocumentId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, formatter)
    }
}

/// Where a document floats.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FloatingDocument {
    /// Its window or panel.
    pub(crate) id: FloatingDocumentId,
    /// The place and the size.
    pub(crate) place: FloatingDocumentPlace,
}

/// The place and the size of a floating document, in a window of its own or as a panel inside the main window (DOCWELL-074).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FloatingDocumentPlace {
    /// Where it is and how large.
    pub(crate) bounds: FloatingBounds,
    /// The monitor whose logical pixels the bounds count in, once it is known.
    pub(crate) monitor: Option<MonitorId>,
}

/// A part of the screen that shows documents with a row of tabs of its own (DOCWELL-068).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DocumentArea {
    /// A group in the document well of the main window (DOCWELL-077).
    Group(DocumentGroupId),
    /// The window or the panel of a floating document.
    Floating(FloatingDocumentId),
}

impl FloatingDocumentPlace {
    /// Returns the place as it is remembered with the solution, in whole pixels (SOLSTATE-036).
    pub(crate) fn to_remembered(&self) -> RememberedFloatingPlace {
        let FloatingBounds { x, y, width, height } = self.bounds;
        let [x, y, width, height] = [x, y, width, height].map(whole_pixels);
        RememberedFloatingPlace { x, y, width, height, monitor: self.monitor.as_ref().map(|monitor| monitor.as_str().to_owned()) }
    }

    /// Returns the place that was remembered.
    pub(crate) fn from_remembered(remembered: &RememberedFloatingPlace) -> Self {
        let [x, y, width, height] = [remembered.x, remembered.y, remembered.width, remembered.height].map(f32::from);
        Self { bounds: FloatingBounds { x, y, width, height }, monitor: remembered.monitor.as_deref().map(MonitorId::new) }
    }
}

/// Returns `length` in whole pixels. One that no screen has becomes the nearest that can be kept.
#[expect(clippy::cast_possible_truncation, reason = "a cast to a smaller whole number stops at its limits, and a place that far out is moved within reach")]
const fn whole_pixels(length: f32) -> i16 {
    length.round() as i16
}

#[cfg(test)]
#[path = "../tests/unit/floating_document.rs"]
mod tests;
