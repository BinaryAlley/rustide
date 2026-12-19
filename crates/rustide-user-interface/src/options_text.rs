//! The [`OptionsText`] type.

use std::{fmt, rc::Rc};

use gpui::{App, SharedString};

/// A text on a page of the options window that the user cannot change (OPTIONS-041).
#[derive(Clone)]
pub enum OptionsText {
    /// Always the same text.
    Fixed(&'static str),
    /// A text that follows something, such as the number of connected agents. It is asked each time the page is drawn, so it answers from memory. The window is
    /// drawn again when a setting changes; whatever else the text follows calls [`App::refresh_windows`] when it changes.
    Following(Rc<dyn Fn(&App) -> SharedString>),
}

impl OptionsText {
    /// Returns the text as it is now.
    pub(crate) fn now(&self, app: &App) -> SharedString {
        match self {
            Self::Fixed(text) => SharedString::new_static(text),
            Self::Following(text) => text(app),
        }
    }
}

impl fmt::Debug for OptionsText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fixed(text) => formatter.debug_tuple("Fixed").field(text).finish(),
            Self::Following(_) => formatter.write_str("Following"),
        }
    }
}
