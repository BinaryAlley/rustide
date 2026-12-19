//! The [`SharedSearch`] type, and the settings that keep it (FINDFILES-007, QUICKFIND-005).

use gpui::App;
use rustide_text_search::{SearchOption, TextQuery};

use crate::{EarlierTexts, Setting, SettingsRegistry};

/// The texts that were searched for last.
const EARLIER_TEXTS: Setting<EarlierTexts> = Setting {
    name: "find-in-files.earlier-texts",
    default: EarlierTexts::new(),
    description: "The last 20 texts that were searched for with Find in Files, the latest first.",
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

/// What the user searched for last, which every feature that searches texts begins with and keeps for the others.
///
/// No feature needs another one for it: each calls [`SharedSearch::register`] when it is registered itself. What changes it is the user's own search; a search
/// of an agent leaves it as it is (FINDFILES-064).
#[derive(Debug, Clone, Copy)]
pub struct SharedSearch;

impl SharedSearch {
    /// Registers the settings that keep it, unless another feature did so before.
    ///
    /// # Errors
    ///
    /// Returns the name of a setting that something else has registered.
    pub fn register(app: &mut App) -> Result<(), &'static str> {
        if SettingsRegistry::is_registered(app, EARLIER_TEXTS.name) {
            return Ok(());
        }
        SettingsRegistry::register(app, &EARLIER_TEXTS)?;
        for setting in [&MATCH_CASE, &MATCH_WHOLE_WORD, &USE_REGULAR_EXPRESSIONS] {
            SettingsRegistry::register(app, setting)?;
        }
        Ok(())
    }

    /// Returns the text that was searched for last, with the options as they are now. The text is empty when nothing was searched for yet.
    pub fn last_query(app: &App) -> TextQuery {
        TextQuery {
            text: Self::earlier_texts(app).latest().unwrap_or_default().to_owned(),
            should_match_case: SettingsRegistry::get(app, &MATCH_CASE),
            should_match_whole_word: SettingsRegistry::get(app, &MATCH_WHOLE_WORD),
            should_use_expressions: SettingsRegistry::get(app, &USE_REGULAR_EXPRESSIONS),
        }
    }

    /// Returns the texts that the user searched for last.
    pub fn earlier_texts(app: &App) -> EarlierTexts {
        SettingsRegistry::get(app, &EARLIER_TEXTS)
    }

    /// Makes `text` the one that was searched for last.
    pub fn keep_text(app: &mut App, text: &str) {
        let texts = Self::earlier_texts(app).with_latest(text);
        SettingsRegistry::set(app, &EARLIER_TEXTS, texts);
    }

    /// Keeps `is_on` for `option` as the user's last choice.
    pub fn keep_option(app: &mut App, option: SearchOption, is_on: bool) {
        let setting = match option {
            SearchOption::MatchCase => &MATCH_CASE,
            SearchOption::MatchWholeWord => &MATCH_WHOLE_WORD,
            SearchOption::UseRegularExpressions => &USE_REGULAR_EXPRESSIONS,
        };
        SettingsRegistry::set(app, setting, is_on);
    }

    /// Keeps the options of `query` as the user's last choices. Its text stays out of the earlier ones.
    pub fn keep_options(app: &mut App, query: &TextQuery) {
        for option in SearchOption::ALL {
            Self::keep_option(app, option, query.is_on(option));
        }
    }
}
