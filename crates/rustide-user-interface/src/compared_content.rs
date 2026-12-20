//! The [`ComparedContent`] type.

use gpui::SharedString;
use rustide_text::{TextEncoding, TextSnapshot};

/// What one of two versions of a file holds, as far as it can be shown ([`crate::ComparedVersion`]).
#[derive(Debug, Clone)]
pub enum ComparedContent {
    /// A text.
    Text {
        /// The text.
        text: TextSnapshot,
        /// The encoding that it is written in.
        encoding: TextEncoding,
    },
    /// Something that is not shown, such as a picture.
    NotShown {
        /// Why not, as a sentence.
        reason: SharedString,
    },
}

impl ComparedContent {
    /// Returns the text with its encoding, if there is one.
    pub(crate) const fn text(&self) -> Option<(&TextSnapshot, TextEncoding)> {
        match self {
            Self::Text { text, encoding } => Some((text, *encoding)),
            Self::NotShown { .. } => None,
        }
    }

    /// Returns why nothing is shown, if so.
    pub(crate) const fn reason(&self) -> Option<&SharedString> {
        match self {
            Self::Text { .. } => None,
            Self::NotShown { reason } => Some(reason),
        }
    }
}
