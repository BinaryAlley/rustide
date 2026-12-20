//! The [`LanguageKnowledge`] type.

use gpui::{App, Global};

/// What the language services know of the code, of which the shell tells everyone who observes this global that it has become more or something else: the one
/// way to say so, whatever the cause (SYNTAX-083). A solution that the language host has loaded is one, also when a new host had to load it again.
///
/// It says only that something has changed, not what, and it carries no answers. Whoever shows something that came from a language service asks for it again:
/// at once when it is on the screen, and otherwise when it is shown next. Until the new answer is there, the old one stays.
#[derive(Debug, Default)]
pub struct LanguageKnowledge {
    /// How often it has changed.
    change_count: u64,
    /// Whether the language services are loading a solution, or are about to.
    is_loading: bool,
}

impl Global for LanguageKnowledge {}

impl LanguageKnowledge {
    /// Tells everyone who observes this global in `app` that the language services know more or something else from now on. What is asked of them after this
    /// call must be answered from the new knowledge.
    pub fn mark_changed(app: &mut App) {
        let knowledge = app.default_global::<Self>();
        knowledge.change_count = knowledge.change_count.saturating_add(1);
    }

    /// Notes whether the language services are loading a solution, or are about to once its file has been read. Until that has ended, whatever it led to, they
    /// know each document only by itself, so what they say about the whole solution is wrong. Observers are told when this changes.
    pub fn set_loading(app: &mut App, is_loading: bool) {
        if Self::is_loading(app) != is_loading {
            app.default_global::<Self>().is_loading = is_loading;
        }
    }

    /// Returns whether the language services are loading a solution, or are about to.
    pub fn is_loading(app: &App) -> bool {
        app.try_global::<Self>().is_some_and(|knowledge| knowledge.is_loading)
    }

    /// Returns how often it has changed, so that whoever was hidden meanwhile sees whether its answers are from before.
    pub fn change_count(app: &App) -> u64 {
        app.try_global::<Self>().map_or(0, |knowledge| knowledge.change_count)
    }
}
