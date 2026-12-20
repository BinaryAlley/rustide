//! The [`SharedSearch`] type, and the settings that keep it (FINDFILES-007, QUICKFIND-005).

use gpui::{App, Global, SharedString};
use rustide_commands::{CommandArguments, CommandParameter, ParameterKind};
use rustide_text_search::{SearchOption, TextQuery};

use crate::{EarlierTexts, Setting, SettingsRegistry, StatusMessage};

/// The texts that were searched for last.
const EARLIER_TEXTS: Setting<EarlierTexts> = Setting {
    name: "find-in-files.earlier-texts",
    default: EarlierTexts::new(),
    description: "The last 20 texts that were searched for with Quick Find or Find in Files, the latest first.",
};

/// Whether the next search tells capitals from small letters.
const MATCH_CASE: Setting<bool> =
    Setting { name: "find-in-files.match-case", default: false, description: "Whether Quick Find and Find in Files tell capitals from small letters." };

/// Whether the next search finds only whole words.
const MATCH_WHOLE_WORD: Setting<bool> =
    Setting { name: "find-in-files.match-whole-word", default: false, description: "Whether Quick Find and Find in Files find only whole words." };

/// Whether the next search takes its text as a regular expression.
const USE_REGULAR_EXPRESSIONS: Setting<bool> = Setting {
    name: "find-in-files.use-regular-expressions",
    default: false,
    description: "Whether Quick Find and Find in Files take the search text as a regular expression.",
};

/// What the user searched for last, which every feature that searches texts begins with and keeps for the others.
///
/// No feature needs another one for it: each calls [`SharedSearch::register`] when it is registered itself. What changes it is the user's own search; a search
/// of an agent leaves it as it is (FINDFILES-064).
#[derive(Debug, Clone, Copy)]
pub struct SharedSearch;

impl SharedSearch {
    /// Whether a search begins with the selected text or the word at the caret (QUICKFIND-003, FINDFILES-005).
    pub const FILL_FROM_EDITOR: Setting<bool> = Setting {
        name: "find.fill-from-editor",
        default: true,
        description: "Whether Quick Find and Find in Files begin with the text that is selected in the editor, or the word at the caret.",
    };
    /// What every command that searches takes: the text and the options, in the order of [`SearchOption::ALL`]. [`Self::query_with`] reads them.
    pub const PARAMETERS: [CommandParameter; 4] = [
        CommandParameter {
            name: "text",
            description: "The text to search for; when left out, the one that was searched for last, or that of the open box of Quick Find for its commands.",
            kind: ParameterKind::Text,
            is_required: false,
        },
        CommandParameter {
            name: SearchOption::MatchCase.name(),
            description: "Whether capitals and small letters differ: true or false; as the user chose last when left out.",
            kind: ParameterKind::Text,
            is_required: false,
        },
        CommandParameter {
            name: SearchOption::MatchWholeWord.name(),
            description: "Whether only whole words match: true or false; as the user chose last when left out.",
            kind: ParameterKind::Text,
            is_required: false,
        },
        CommandParameter {
            name: SearchOption::UseRegularExpressions.name(),
            description: "Whether the text is a regular expression: true or false; as the user chose last when left out.",
            kind: ParameterKind::Text,
            is_required: false,
        },
    ];
    /// Whether the status bar says that a search began again at the other end (QUICKFIND-040). [`Self::inform`] follows it.
    pub const SHOW_INFORMATIONAL_MESSAGES: Setting<bool> = Setting {
        name: "find.show-informational-messages",
        default: true,
        description: "Whether the status bar says that Quick Find or Find in Files began again at the other end.",
    };
    /// Whether the status bar says that nothing was found (QUICKFIND-040). [`Self::warn`] follows it.
    pub const SHOW_WARNING_MESSAGES: Setting<bool> = Setting {
        name: "find.show-warning-messages",
        default: true,
        description: "Whether the status bar says that Quick Find or Find in Files did not find the text.",
    };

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
        let messages = [&Self::FILL_FROM_EDITOR, &Self::SHOW_INFORMATIONAL_MESSAGES, &Self::SHOW_WARNING_MESSAGES];
        for setting in [&MATCH_CASE, &MATCH_WHOLE_WORD, &USE_REGULAR_EXPRESSIONS].into_iter().chain(messages) {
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

    /// Returns `query` with what `arguments` say instead: the text as `text`, and each option by its name ([`SearchOption::name`]) as `true` or `false`.
    ///
    /// # Errors
    ///
    /// Returns which option has another value.
    pub fn query_with(mut query: TextQuery, arguments: &CommandArguments) -> Result<TextQuery, String> {
        if let Some(text) = arguments.get("text") {
            text.clone_into(&mut query.text);
        }
        for option in SearchOption::ALL {
            let Some(value) = arguments.get(option.name()) else { continue };
            let is_on = value.parse().map_err(|_| format!("{} is either true or false.", option.name()))?;
            match option {
                SearchOption::MatchCase => query.should_match_case = is_on,
                SearchOption::MatchWholeWord => query.should_match_whole_word = is_on,
                SearchOption::UseRegularExpressions => query.should_use_expressions = is_on,
            }
        }
        Ok(query)
    }

    /// Returns whether a search begins with the text at hand in the editor, as the user chose it.
    pub fn fills_from_editor(app: &App) -> bool {
        SettingsRegistry::get(app, &Self::FILL_FROM_EDITOR)
    }

    /// Says `message`, that a search began again at the other end, in the status bar, unless the user wants no such messages.
    pub fn inform(app: &mut App, message: impl Into<SharedString>) {
        if SettingsRegistry::get(app, &Self::SHOW_INFORMATIONAL_MESSAGES) {
            Self::say(app, message.into());
        }
    }

    /// Says `message`, that nothing was found, in the status bar, unless the user wants no such messages.
    pub fn warn(app: &mut App, message: impl Into<SharedString>) {
        if SettingsRegistry::get(app, &Self::SHOW_WARNING_MESSAGES) {
            Self::say(app, message.into());
        }
    }

    /// Takes the last message of a search back, if it still stands in the status bar. A feature calls it when the next search begins, which the message has
    /// nothing to do with (QUICKFIND-013).
    pub fn take_message_back(app: &mut App) {
        if let Some(message) = app.default_global::<SearchMessage>().0.take() {
            StatusMessage::take_back(app, &message);
        }
    }

    /// Shows `message` in the status bar until it is taken back or another one comes.
    fn say(app: &mut App, message: SharedString) {
        StatusMessage::set(app, message.clone());
        app.set_global(SearchMessage(Some(message)));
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

/// The last message that a search has shown in the status bar, until it is taken back.
#[derive(Debug, Default)]
struct SearchMessage(Option<SharedString>);

impl Global for SearchMessage {}
