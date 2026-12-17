//! The [`Theme`] type.

use crate::{ThemeColors, ThemeFonts, ThemeMetrics, dark_theme};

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
}

impl Theme {
    /// Returns the Dark theme, Rustide's default.
    pub fn dark() -> Self {
        dark_theme::dark_theme()
    }
}
