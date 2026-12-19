//! The [`NewText`] type, and the settings that keep it (FINDFILES-007, QUICKFIND-024).

use gpui::App;
use rustide_commands::{CommandArguments, CommandParameter, ParameterKind};
use rustide_text_search::{MAXIMUM_TEXT_LENGTH, ReplacementText, TextQuery};

use crate::{EarlierTexts, Setting, SettingsRegistry};

/// The new text of the last replacement, which can be empty, unlike the earlier ones.
const NEW_TEXT: Setting<String> = Setting {
    name: "find-in-files.new-text",
    default: String::new(),
    description: "The text that Quick Replace or Replace in Files puts in the place of what it finds. An empty text deletes what it finds.",
};

/// The new texts that were used last.
const EARLIER_NEW_TEXTS: Setting<EarlierTexts> = Setting {
    name: "find-in-files.earlier-new-texts",
    default: EarlierTexts::new(),
    description: "The last 20 new texts that were used with Quick Replace or Replace in Files, the latest first.",
};

/// Whether the next replacement takes over capitals.
const PRESERVE_CASE: Setting<bool> = Setting {
    name: "find-in-files.preserve-case",
    default: false,
    description: "Whether Quick Replace and Replace in Files give the new text the capitals of the text that it replaces.",
};

/// What takes the place of the matches, and how. That of the user's last replacement is kept for the next one, in whichever feature that is: like
/// [`crate::SharedSearch`], each registers the settings when it is registered itself, and a replacement of an agent leaves them as they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewText {
    /// The text. An empty one deletes the matches.
    pub text: String,
    /// Whether it takes over the capitals of the match.
    pub should_preserve_case: bool,
}

impl NewText {
    /// What every command that replaces takes besides [`crate::SharedSearch::PARAMETERS`]: the new text, and whether it takes over capitals.
    /// [`Self::from_arguments`] reads them.
    pub const PARAMETERS: [CommandParameter; 2] = [
        CommandParameter {
            name: "newText",
            description: "The text that takes the place of what is found, of at most 10000 characters. An empty one deletes what is found. With regular expressions $1 and ${name} stand for what the groups matched, $0 for the whole match, $$ for a $, and \\n, \\t and \\\\ for a line break, a tab and a backslash.",
            kind: ParameterKind::Text,
            is_required: true,
        },
        CommandParameter {
            name: "preserveCase",
            description: "Whether the new text takes over the capitals of what is found: true or false; as the user chose last when left out.",
            kind: ParameterKind::Text,
            is_required: false,
        },
    ];

    /// Registers the settings that keep it, unless another feature did so before.
    ///
    /// # Errors
    ///
    /// Returns the name of a setting that something else has registered.
    pub fn register(app: &mut App) -> Result<(), &'static str> {
        if SettingsRegistry::is_registered(app, NEW_TEXT.name) {
            return Ok(());
        }
        SettingsRegistry::register(app, &NEW_TEXT)?;
        SettingsRegistry::register(app, &EARLIER_NEW_TEXTS)?;
        SettingsRegistry::register(app, &PRESERVE_CASE)
    }

    /// Returns what the user chose last.
    pub fn chosen_last(app: &App) -> Self {
        Self { text: SettingsRegistry::get(app, &NEW_TEXT), should_preserve_case: SettingsRegistry::get(app, &PRESERVE_CASE) }
    }

    /// Returns what `arguments` give: the text as `newText`, and Preserve case as `preserveCase`, which is as the user chose it last when they do not say.
    ///
    /// # Errors
    ///
    /// Returns that there is no text, because deleting every match is nothing that should happen by mistake (FINDFILES-059), or that Preserve case is neither
    /// on nor off.
    pub fn from_arguments(arguments: &CommandArguments, app: &App) -> Result<Self, String> {
        if arguments.get("newText").is_none() {
            return Err("newText is missing. An empty one deletes what is found.".to_owned());
        }
        Self::chosen_last(app).with(arguments)
    }

    /// Returns it with what `arguments` say instead, if they do.
    ///
    /// # Errors
    ///
    /// Returns that Preserve case is neither on nor off.
    pub fn with(mut self, arguments: &CommandArguments) -> Result<Self, String> {
        if let Some(text) = arguments.get("newText") {
            text.clone_into(&mut self.text);
        }
        if let Some(value) = arguments.get("preserveCase") {
            self.should_preserve_case = value.parse().map_err(|_| "preserveCase is either true or false.".to_owned())?;
        }
        Ok(self)
    }

    /// Returns the new texts that the user used last, the latest first.
    pub fn earlier_texts(app: &App) -> EarlierTexts {
        SettingsRegistry::get(app, &EARLIER_NEW_TEXTS)
    }

    /// Keeps `is_on` for Preserve case as the user's last choice.
    pub fn keep_preserve_case(app: &mut App, is_on: bool) {
        SettingsRegistry::set(app, &PRESERVE_CASE, is_on);
    }

    /// Makes `text` the one that was used last. An empty one does not join the earlier ones.
    pub fn keep_text(app: &mut App, text: &str) {
        let texts = Self::earlier_texts(app).with_latest(text);
        SettingsRegistry::set(app, &EARLIER_NEW_TEXTS, texts);
        SettingsRegistry::set(app, &NEW_TEXT, text.to_owned());
    }

    /// Keeps it as the user's last choice.
    pub fn keep(&self, app: &mut App) {
        Self::keep_text(app, &self.text);
        Self::keep_preserve_case(app, self.should_preserve_case);
    }

    /// Checks that it is not too long (FINDFILES-057).
    ///
    /// # Errors
    ///
    /// Returns that it is, in a sentence.
    pub fn check(&self) -> Result<(), String> {
        let is_too_long = self.text.chars().nth(MAXIMUM_TEXT_LENGTH).is_some();
        if is_too_long { Err(format!("The new text has more than {MAXIMUM_TEXT_LENGTH} characters.")) } else { Ok(()) }
    }

    /// Returns it as what takes the place of the matches of `query`.
    pub fn for_query(&self, query: &TextQuery) -> ReplacementText {
        ReplacementText { text: self.text.clone(), should_use_expressions: query.should_use_expressions, should_preserve_case: self.should_preserve_case }
    }
}
