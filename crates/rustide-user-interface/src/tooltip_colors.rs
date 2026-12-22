//! The [`TooltipColors`] type: whether tooltips are light boxes or dark ones.

use rustide_theme::{ThemeColor, ThemeColors};

/// The colors of the tooltips, as the user chooses them on the page Environment > General (OPTENV-023).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum TooltipColors {
    /// A light box with dark text (THEMEDARK-105).
    #[default]
    Light,
    /// A dark box with light text (THEMEDARK-340).
    Dark,
}

impl TooltipColors {
    /// Returns the fill, the border and the text color of a tooltip, out of `colors`.
    pub(crate) const fn of(self, colors: &ThemeColors) -> (ThemeColor, ThemeColor, ThemeColor) {
        match self {
            Self::Light => (colors.tooltip_fill, colors.tooltip_border, colors.tooltip_text),
            Self::Dark => (colors.tooltip_dark_fill, colors.tooltip_dark_border, colors.tooltip_dark_text),
        }
    }
}
