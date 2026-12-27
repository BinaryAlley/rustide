//! The [`LanguageHostStops`] type.

use gpui::{App, Global};

/// How often the language host has stopped by itself, of which the shell tells everyone who observes this global. What was asked of the host before goes
/// nowhere, and what only that run of it could act on, such as a list of quick actions, is of no use any more (QUICKACT-026).
///
/// What the host said about the code stays true until it knows something else, which is what [`crate::LanguageKnowledge`] tells.
#[derive(Debug, Default)]
pub struct LanguageHostStops {
    /// How often.
    count: u64,
}

impl Global for LanguageHostStops {}

impl LanguageHostStops {
    /// Tells everyone who observes this global in `app` that the language host has stopped once more.
    pub fn mark_stopped(app: &mut App) {
        let stops = app.default_global::<Self>();
        stops.count = stops.count.saturating_add(1);
    }

    /// Returns how often the language host has stopped, so that whoever was hidden meanwhile sees whether what it has is from before.
    pub fn count(app: &App) -> u64 {
        app.try_global::<Self>().map_or(0, |stops| stops.count)
    }
}
