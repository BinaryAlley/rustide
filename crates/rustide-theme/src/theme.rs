//! The [`Theme`] type.

use crate::{ClassificationStyles, ThemeColors, ThemeFonts, ThemeMetrics, dark_theme};

/// A complete set of theme tokens.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    /// The theme's name.
    pub name: &'static str,
    /// The colors.
    pub colors: ThemeColors,
    /// The sizes and spacing.
    pub metrics: ThemeMetrics,
    /// The fonts.
    pub fonts: ThemeFonts,
    /// The colors of code, by the classification of each piece of it (specs/editor/syntax-coloring.md).
    pub classification_styles: ClassificationStyles,
}

impl Theme {
    /// Returns the Dark theme, Rustide's default.
    pub fn dark() -> Self {
        dark_theme::dark_theme()
    }
}
