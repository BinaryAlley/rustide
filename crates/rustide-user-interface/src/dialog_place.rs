//! The [`DialogPlace`] type.

use gpui::{Pixels, Point, Size};

/// How large a dialog is and where, seen from the window that it opens over, so that it goes along when that window is elsewhere the next time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialogPlace {
    /// The size.
    pub size: Size<Pixels>,
    /// How far its middle is from the middle of the other window.
    pub offset: Point<Pixels>,
}

impl DialogPlace {
    /// Returns the place in the middle of the other window for a dialog as large as `size`.
    pub fn in_middle(size: Size<Pixels>) -> Self {
        Self { size, offset: Point::default() }
    }
}
