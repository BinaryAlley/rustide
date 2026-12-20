//! The [`Refusal`] type.

use gpui::{App, Global};
use rustide_user_interface::StatusMessage;

/// The reason in the status bar why a search, a step or a replacement did not begin or did not go on. It goes when the next one begins, because it has nothing
/// to do with that (FINDFILES-083).
#[derive(Debug, Default)]
pub(crate) struct Refusal(Option<String>);

impl Global for Refusal {}

impl Refusal {
    /// Shows `reason` in the status bar.
    pub(crate) fn show(app: &mut App, reason: String) {
        StatusMessage::set(app, reason.clone());
        Self::note(app, reason);
    }

    /// Takes note of `reason`, which the status bar shows because a command was refused with it.
    pub(crate) fn note(app: &mut App, reason: String) {
        app.set_global(Self(Some(reason)));
    }

    /// Puts the status bar back to how it is without a message, if the last reason still stands there. What somebody else has written there since stays.
    pub(crate) fn take_back(app: &mut App) {
        let Some(reason) = app.default_global::<Self>().0.take() else { return };
        if StatusMessage::text(app) == reason && StatusMessage::command(app).is_none() {
            StatusMessage::set(app, StatusMessage::READY);
        }
    }
}
