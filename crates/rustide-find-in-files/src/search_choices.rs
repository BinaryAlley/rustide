//! The [`SearchChoices`] type, and the settings that keep it (FINDFILES-007).

use gpui::App;
use rustide_user_interface::{Setting, SettingsRegistry};

use crate::{earlier_texts::EarlierTexts, look_in::LookIn, text_query::TextQuery};

/// The texts that were searched for last.
const EARLIER_TEXTS: Setting<EarlierTexts> = Setting {
    name: "find-in-files.earlier-texts",
    default: EarlierTexts::new(),
    description: "The last 20 texts that were searched for with Find in Files, the latest first.",
};

/// Where the next search looks.
const LOOK_IN: Setting<LookIn> = Setting {
    name: "find-in-files.look-in",
    default: LookIn::EntireSolution,
    description: "Where Find in Files looks: entire-solution, current-project, current-directory, all-open-documents or current-document.",
};

/// Whether the next search tells capitals from small letters.
const MATCH_CASE: Setting<bool> =
    Setting { name: "find-in-files.match-case", default: false, description: "Whether Find in Files tells capitals from small letters." };

/// Whether the next search finds only whole words.
const MATCH_WHOLE_WORD: Setting<bool> =
    Setting { name: "find-in-files.match-whole-word", default: false, description: "Whether Find in Files finds only whole words." };

/// Whether the next search takes its text as a regular expression.
const USE_REGULAR_EXPRESSIONS: Setting<bool> = Setting {
    name: "find-in-files.use-regular-expressions",
    default: false,
    description: "Whether Find in Files takes the search text as a regular expression.",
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
        SettingsRegistry::register(app, &EARLIER_TEXTS)?;
        SettingsRegistry::register(app, &LOOK_IN)?;
        for setting in [&MATCH_CASE, &MATCH_WHOLE_WORD, &USE_REGULAR_EXPRESSIONS] {
            SettingsRegistry::register(app, setting)?;
        }
        Ok(())
    }

    /// Returns what the user chose last. The text is empty when nothing was searched for yet.
    pub(crate) fn chosen_last(app: &App) -> Self {
        let query = TextQuery {
            text: Self::earlier_texts(app).latest().unwrap_or_default().to_owned(),
            should_match_case: SettingsRegistry::get(app, &MATCH_CASE),
            should_match_whole_word: SettingsRegistry::get(app, &MATCH_WHOLE_WORD),
            should_use_expressions: SettingsRegistry::get(app, &USE_REGULAR_EXPRESSIONS),
        };
        Self { query, look_in: SettingsRegistry::get(app, &LOOK_IN) }
    }

    /// Returns the texts that the user searched for last.
    pub(crate) fn earlier_texts(app: &App) -> EarlierTexts {
        SettingsRegistry::get(app, &EARLIER_TEXTS)
    }

    /// Keeps the choices as the user's last ones.
    pub(crate) fn keep(&self, app: &mut App) {
        let texts = Self::earlier_texts(app).with_latest(&self.query.text);
        SettingsRegistry::set(app, &EARLIER_TEXTS, texts);
        SettingsRegistry::set(app, &LOOK_IN, self.look_in);
        SettingsRegistry::set(app, &MATCH_CASE, self.query.should_match_case);
        SettingsRegistry::set(app, &MATCH_WHOLE_WORD, self.query.should_match_whole_word);
        SettingsRegistry::set(app, &USE_REGULAR_EXPRESSIONS, self.query.should_use_expressions);
    }
}
