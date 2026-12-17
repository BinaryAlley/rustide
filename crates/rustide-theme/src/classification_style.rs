//! The [`ClassificationStyle`] type.

use crate::ThemeColor;

/// How text of one classification is drawn: only its color changes, and links are also underlined (SYNTAX-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClassificationStyle {
    /// The text's color.
    pub color: ThemeColor,
    /// Whether the text is underlined, in its own color.
    pub is_underlined: bool,
}
