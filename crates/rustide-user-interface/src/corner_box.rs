//! The [`CornerBox`] type.

use std::fmt;

use gpui::{AnyView, FocusHandle};

/// A box that a feature puts over the upper right corner of a [`crate::TextSurface`].
///
/// - It decides its own size, also while the user drags it wider, and the surface never moves it from the corner. It is laid out in the room of the text area,
///   so its full width (`max_w_full`) is that of the text area, also when that becomes narrower.
/// - Whether it grows with the zoom of the text is up to it ([`crate::TextSurface::zoom`]).
/// - The surface cuts nothing off: lists that the box opens lie over the text and reach beyond the editor.
/// - The mouse does not reach the text through it.
/// - Keys pressed in it do not reach the text: it is outside the key context of the text, and has one of its own.
/// - The surface owns it: it goes away with the document. So the view must keep the surface as a [`crate::TextSurfaceHandle`], which does not keep the document
///   alive.
#[derive(Clone)]
pub struct CornerBox {
    /// The view.
    pub view: AnyView,
    /// What gets the focus with [`crate::TextSurfaceFocus::CornerBox`].
    pub focus_handle: FocusHandle,
    /// A word that the key context of the text has besides its own while the box is there, such as `QuickFindBox`. With it the feature binds keys that are
    /// pressed in the text, such as Esc, which closes the box before it clears a selection: `Editor && QuickFindBox && !CompletionList`.
    pub key_context: &'static str,
}

impl fmt::Debug for CornerBox {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("CornerBox").field("key_context", &self.key_context).finish_non_exhaustive()
    }
}
