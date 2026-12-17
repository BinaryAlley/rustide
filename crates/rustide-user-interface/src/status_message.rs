//! The [`StatusMessage`] type.

use gpui::{App, Global, SharedString};

/// The text the status bar shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusMessage {
    /// The text.
    text: SharedString,
}

impl Global for StatusMessage {}

impl Default for StatusMessage {
    fn default() -> Self {
        Self { text: Self::READY.into() }
    }
}

impl StatusMessage {
    /// The text shown while the application is idle.
    pub const READY: &str = "Ready";

    /// Shows `text` in the status bar.
    pub fn set(app: &mut App, text: impl Into<SharedString>) {
        app.set_global(Self { text: text.into() });
    }

    /// Returns the text the status bar shows.
    pub fn text(app: &App) -> SharedString {
        app.try_global::<Self>().map_or_else(|| Self::READY.into(), |message| message.text.clone())
    }
}
