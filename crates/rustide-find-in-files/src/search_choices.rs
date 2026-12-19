//! The [`SearchChoices`] type, and the settings that keep it (FINDFILES-007).

use gpui::App;
use rustide_text_search::TextQuery;
use rustide_user_interface::{Setting, SettingsRegistry, SharedSearch};

use crate::{look_in::LookIn, new_text::NewText};

/// Where the next search looks.
const LOOK_IN: Setting<LookIn> = Setting {
    name: "find-in-files.look-in",
    default: LookIn::EntireSolution,
    description: "Where Find in Files looks: entire-solution, current-project, current-directory, all-open-documents or current-document.",
};

/// What a search is told: what to look for and where. Those of the user's last search are kept for the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchChoices {
    /// What to look for.
    pub(crate) query: TextQuery,
    /// Where to look.
    pub(crate) look_in: LookIn,
}

impl SearchChoices {
    /// Registers the settings that keep the choices.
    ///
    /// # Errors
    ///
    /// Returns the name of a setting that is already registered.
    pub(crate) fn register_settings(app: &mut App) -> Result<(), &'static str> {
        SharedSearch::register(app)?;
        NewText::register_settings(app)?;
        SettingsRegistry::register(app, &LOOK_IN)
    }

    /// Returns what the user chose last. The text is empty when nothing was searched for yet.
    pub(crate) fn chosen_last(app: &App) -> Self {
        Self { query: SharedSearch::last_query(app), look_in: SettingsRegistry::get(app, &LOOK_IN) }
    }

    /// Keeps `look_in` as the user's last choice.
    pub(crate) fn keep_look_in(app: &mut App, look_in: LookIn) {
        SettingsRegistry::set(app, &LOOK_IN, look_in);
    }

    /// Keeps where to look and the options as the user's last choices. The text stays out of the earlier ones.
    pub(crate) fn keep_all_but_text(&self, app: &mut App) {
        Self::keep_look_in(app, self.look_in);
        SharedSearch::keep_options(app, &self.query);
    }

    /// Keeps the choices as the user's last ones.
    pub(crate) fn keep(&self, app: &mut App) {
        SharedSearch::keep_text(app, &self.query.text);
        self.keep_all_but_text(app);
    }
}
