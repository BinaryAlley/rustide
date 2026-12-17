//! The [`ActiveTheme`] type.

use gpui::{App, Global};
use rustide_theme::Theme;

/// The theme every part of the user interface draws with.
#[derive(Debug, Clone)]
pub struct ActiveTheme(pub Theme);

impl Global for ActiveTheme {}

impl ActiveTheme {
    /// Returns the active theme, or the Dark theme when none was set.
    pub fn of(app: &App) -> Theme {
        app.try_global::<Self>().map_or_else(Theme::dark, |active| active.0.clone())
    }
}
