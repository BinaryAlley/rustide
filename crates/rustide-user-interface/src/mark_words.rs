//! The [`MarkWords`] type.

use gpui::SharedString;

/// What a feature says beside the marks of one of its kinds, without making it part of the text ([`crate::TextSurface::set_mark_words`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkWords {
    /// What stands behind the end of the line in which a mark ends, small and gray, such as the time of the last step (DEBUGRUN-042).
    pub after_line: Option<SharedString>,
    /// The tooltip of the kind's icon in the margin ([`crate::TextMarkKind::margin_icon`]).
    pub icon_tooltip: Option<SharedString>,
}
