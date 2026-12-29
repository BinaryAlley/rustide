//! The [`Theme`] type.

use crate::{ClassificationStyles, LogicalPixels, ThemeColors, ThemeFonts, ThemeMetrics, dark_theme};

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

    /// Returns the theme for the menu of the quick actions, which is drawn as other menus are but with sizes of its own and no frame around the selected row
    /// (QUICKACT-007).
    #[must_use]
    pub fn of_quick_action_menu(mut self) -> Self {
        self.metrics = self.metrics.of_quick_action_menu();
        self.colors.highlight_border = self.colors.highlight_fill;
        self
    }

    /// Returns the theme for a menu with a title and numbered rows, such as the clipboard history (MENUBAR-060, THEMEDARK-811).
    #[must_use]
    pub fn of_titled_menu(mut self) -> Self {
        self.metrics = self.metrics.of_titled_menu();
        self.colors.highlight_border = self.colors.highlight_fill;
        self.colors.menu_border = self.colors.titled_menu_border;
        self
    }

    /// Returns the theme for a box that lies over a text whose zoom makes it `factor` times as large, and for the lists of that box: they grow and shrink with
    /// the text (QUICKFIND-039). Borders keep their width, but for those of the completion list (COMPLETION-109).
    #[must_use]
    pub fn over_text_at(mut self, factor: f32) -> Self {
        self.metrics = self.metrics.over_text_at(factor);
        self.fonts.user_interface_size = LogicalPixels::new(self.fonts.user_interface_size.get() * factor);
        self
    }
}
