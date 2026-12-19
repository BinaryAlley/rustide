//! The [`TextSurfaceFocus`] type.

/// Which part of a [`crate::TextSurface`] gets the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextSurfaceFocus {
    /// The text.
    Text,
    /// The box over it. Without one nothing gets it.
    CornerBox,
}
