//! The [`Pin`] type.

/// A pin as it is drawn, for a tool window or a document. It shows whether that is pinned: upright while it is, and lying on its side while it is not
/// (DOCK-002, DOCWELL-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pin {
    /// A tool window that is docked, or a document that is pinned.
    Upright,
    /// A tool window that is only slid into view, or a document that is not pinned.
    Lying,
}

impl Pin {
    /// Returns the pin of something that is pinned when `is_pinned` holds.
    pub(crate) const fn of(is_pinned: bool) -> Self {
        if is_pinned { Self::Upright } else { Self::Lying }
    }

    /// Returns the name of its icon.
    pub(crate) const fn icon_name(self) -> &'static str {
        match self {
            Self::Upright => "pin",
            Self::Lying => "pin-lying",
        }
    }
}
