//! The [`NewText`] type, and the settings that keep it (FINDFILES-007).

use gpui::App;
use rustide_text_search::{MAXIMUM_TEXT_LENGTH, ReplacementText, TextQuery};
use rustide_user_interface::{EarlierTexts, Setting, SettingsRegistry};

/// The new text of the last replacement, which can be empty, unlike the earlier ones.
const NEW_TEXT: Setting<String> = Setting {
    name: "find-in-files.new-text",
    default: String::new(),
    description: "The text that Replace in Files puts in the place of what it finds. An empty text deletes what it finds.",
};

/// The new texts that were used last.
const EARLIER_NEW_TEXTS: Setting<EarlierTexts> = Setting {
    name: "find-in-files.earlier-new-texts",
    default: EarlierTexts::new(),
    description: "The last 20 new texts that were used with Replace in Files, the latest first.",
};

/// Whether the next replacement takes over capitals.
const PRESERVE_CASE: Setting<bool> = Setting {
    name: "find-in-files.preserve-case",
    default: false,
    description: "Whether Replace in Files gives the new text the capitals of the text that it replaces.",
};

/// What takes the place of the matches, and how. That of the user's last replacement is kept for the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewText {
    /// The text. An empty one deletes the matches.
    pub(crate) text: String,
    /// Whether it takes over the capitals of the match.
    pub(crate) should_preserve_case: bool,
}

impl NewText {
    /// Registers the settings that keep it.
    ///
    /// # Errors
    ///
    /// Returns the name of a setting that is already registered.
    pub(crate) fn register_settings(app: &mut App) -> Result<(), &'static str> {
        SettingsRegistry::register(app, &NEW_TEXT)?;
        SettingsRegistry::register(app, &EARLIER_NEW_TEXTS)?;
        SettingsRegistry::register(app, &PRESERVE_CASE)
    }

    /// Returns what the user chose last.
    pub(crate) fn chosen_last(app: &App) -> Self {
        Self { text: SettingsRegistry::get(app, &NEW_TEXT), should_preserve_case: SettingsRegistry::get(app, &PRESERVE_CASE) }
    }

    /// Returns the new texts that the user used last, the latest first.
    pub(crate) fn earlier_texts(app: &App) -> EarlierTexts {
        SettingsRegistry::get(app, &EARLIER_NEW_TEXTS)
    }

    /// Keeps `is_on` for Preserve case as the user's last choice.
    pub(crate) fn keep_preserve_case(app: &mut App, is_on: bool) {
        SettingsRegistry::set(app, &PRESERVE_CASE, is_on);
    }

    /// Keeps it as the user's last choice.
    pub(crate) fn keep(&self, app: &mut App) {
        let texts = Self::earlier_texts(app).with_latest(&self.text);
        SettingsRegistry::set(app, &EARLIER_NEW_TEXTS, texts);
        SettingsRegistry::set(app, &NEW_TEXT, self.text.clone());
        Self::keep_preserve_case(app, self.should_preserve_case);
    }

    /// Checks that it is not too long (FINDFILES-057).
    ///
    /// # Errors
    ///
    /// Returns that it is, in a sentence.
    pub(crate) fn check(&self) -> Result<(), String> {
        let is_too_long = self.text.chars().nth(MAXIMUM_TEXT_LENGTH).is_some();
        if is_too_long { Err(format!("The new text has more than {MAXIMUM_TEXT_LENGTH} characters.")) } else { Ok(()) }
    }

    /// Returns it as what takes the place of the matches of `query`.
    pub(crate) fn for_query(&self, query: &TextQuery) -> ReplacementText {
        ReplacementText { text: self.text.clone(), should_use_expressions: query.should_use_expressions, should_preserve_case: self.should_preserve_case }
    }
}
