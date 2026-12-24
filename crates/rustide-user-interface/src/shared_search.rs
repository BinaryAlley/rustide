//! The [`SharedSearch`] type, and the settings that keep it (FINDFILES-007, QUICKFIND-005).

use gpui::{App, Global};
use rustide_commands::{CommandArguments, CommandOrigin, CommandParameter, Guarded, ParameterKind, ReadingNeeds};
use rustide_text_search::{SearchOption, TextPattern, TextQuery};

use crate::{AgentPermissions, CommandDispatcher, EarlierTexts, Setting, SettingsRegistry, StatusMessage, withheld_texts::WithheldTexts};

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
///
/// The text of a search can be a selection of a sensitive output, which is kept from AI agents (DEBUGRUN-082). So the text goes from feature to feature as a
/// [`Guarded`] value, and this is what each feature relies on and keeps to:
///
/// - A feature that takes a text out of a document or a tool window guards it there with what that one needs, and keeps it guarded in its box, its running
///   search and the arguments of a command that hands it on. It says so once with [`Self::note_withheld`], and [`Self::take_typed_text`] says what becomes of
///   the text while somebody types.
/// - The field that shows the text knows what an agent needs to read it ([`crate::TextField::set_reading_needs`]), so that no command takes it out there.
/// - [`Self::keep_text`] writes down only what everybody may read. A guarded text is the last search for as long as Rustide runs and is among no earlier ones.
/// - [`Self::query_with`] refuses an agent that searches without a text of its own while the last one is kept from it.
/// - What a search found, that it found nothing and that it began again tells something of the text it looked through and of the text it looked for. It is
///   guarded with the needs of both, in every state and in what is said with [`Self::inform`] and [`Self::warn`].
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
    pub fn last_query(app: &App) -> Guarded<TextQuery> {
        let guarded_text = app.try_global::<GuardedLastText>().and_then(|last| last.0.clone());
        let last_text = guarded_text.unwrap_or_else(|| Guarded::open(Self::earlier_texts(app).latest().unwrap_or_default().to_owned()));
        last_text.map(|text| TextQuery {
            text,
            should_match_case: SettingsRegistry::get(app, &MATCH_CASE),
            should_match_whole_word: SettingsRegistry::get(app, &MATCH_WHOLE_WORD),
            should_use_expressions: SettingsRegistry::get(app, &USE_REGULAR_EXPRESSIONS),
        })
    }

    /// Returns `query` with what `arguments` say instead: the text as `text`, and each option by its name ([`SearchOption::name`]) as `true` or `false`.
    ///
    /// # Errors
    ///
    /// Returns which option has another value, or what an agent is told that would search for a text which it may not read.
    pub fn query_with(app: &App, query: Guarded<TextQuery>, arguments: &CommandArguments) -> Result<Guarded<TextQuery>, String> {
        let guarded = match arguments.guarded("text").cloned() {
            Some(given) => given.map(|text| TextQuery { text, ..query.unguarded().clone() }),
            None => query,
        };
        AgentPermissions::check_needs(app, guarded.needs())?;
        let mut changed = guarded.unguarded().clone();
        for option in SearchOption::ALL {
            let Some(value) = arguments.get(option.name()) else { continue };
            let is_on = value.parse().map_err(|_| format!("{} is either true or false.", option.name()))?;
            match option {
                SearchOption::MatchCase => changed.should_match_case = is_on,
                SearchOption::MatchWholeWord => changed.should_match_whole_word = is_on,
                SearchOption::UseRegularExpressions => changed.should_use_expressions = is_on,
            }
        }
        Ok(guarded.with_value(changed))
    }

    /// Takes note of `text`, which goes from a sensitive output into a search box, and returns it as the box holds it. Everything that a person makes of it
    /// there is compared with it. When another output had the same text, an agent needs the permissions of both. A text that everybody may read changes
    /// nothing.
    pub fn note_withheld(app: &mut App, text: &Guarded<String>) -> Guarded<String> {
        let known = app.default_global::<WithheldTexts>().note(text);
        Guarded::new(text.unguarded().clone(), known)
    }

    /// Returns `text`, which was typed into a box that held `before`, as what the box holds now, and takes note of it when it is withheld from agents.
    ///
    /// A text of an agent and one that has nothing to do with a guarded one is open. One that a person has only changed still gives some of the guarded text
    /// away and stays as guarded: one of two or more characters that begins or ends as the text that came from the output, or one that has three characters in
    /// a row in common with it, whatever the capitals. After something else was typed, a text that was guarded in a box before is guarded again (DEBUGRUN-082).
    pub fn take_typed_text(app: &mut App, before: &Guarded<String>, text: String) -> Guarded<String> {
        if let Some(needs) = Self::needs_without_comparing(app, before, &text) {
            return Guarded::new(text, needs);
        }
        let needs = app.default_global::<WithheldTexts>().take_change(before, &text);
        Guarded::new(text, needs)
    }

    /// Returns what [`Self::take_typed_text`] returns, without taking note of it.
    pub fn with_typed_text(app: &App, before: &Guarded<String>, text: String) -> Guarded<String> {
        if let Some(needs) = Self::needs_without_comparing(app, before, &text) {
            return Guarded::new(text, needs);
        }
        let needs = app
            .try_global::<WithheldTexts>()
            .map_or_else(|| WithheldTexts::default().needs_after_change(before, &text), |withheld| withheld.needs_after_change(before, &text));
        Guarded::new(text, needs)
    }

    /// Returns what an agent needs to read `text`, which was typed into a box that held `before`, when that does not depend on what it has in common with a
    /// guarded text: an agent typed it, or nothing changed.
    fn needs_without_comparing(app: &App, before: &Guarded<String>, text: &str) -> Option<ReadingNeeds> {
        if matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            return Some(ReadingNeeds::default());
        }
        (text == before.unguarded()).then(|| before.needs().clone())
    }

    /// Returns the pattern that `query` stands for, for a command that searches for it.
    ///
    /// # Errors
    ///
    /// Returns why there is none, as the command answers it. The reason can repeat some of the text, so it is as guarded ([`CommandDispatcher::reason_for`]).
    pub fn pattern_of(app: &mut App, query: &Guarded<TextQuery>) -> Result<TextPattern, String> {
        TextPattern::new(query.unguarded()).map_err(|reason| CommandDispatcher::reason_for(app, query.with_value(reason)))
    }

    /// Returns whether a search begins with the text at hand in the editor, as the user chose it.
    pub fn fills_from_editor(app: &App) -> bool {
        SettingsRegistry::get(app, &Self::FILL_FROM_EDITOR)
    }

    /// Says `message`, that a search began again at the other end, in the status bar, unless the user wants no such messages.
    pub fn inform(app: &mut App, message: impl Into<Guarded<String>>) {
        if SettingsRegistry::get(app, &Self::SHOW_INFORMATIONAL_MESSAGES) {
            Self::say(app, message.into());
        }
    }

    /// Says `message`, that nothing was found, in the status bar, unless the user wants no such messages.
    pub fn warn(app: &mut App, message: impl Into<Guarded<String>>) {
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
    fn say(app: &mut App, message: Guarded<String>) {
        app.set_global(SearchMessage(Some(message.unguarded().clone())));
        StatusMessage::set_guarded(app, message);
    }

    /// Returns the texts that the user searched for last.
    pub fn earlier_texts(app: &App) -> EarlierTexts {
        SettingsRegistry::get(app, &EARLIER_TEXTS)
    }

    /// Makes `text` the one that was searched for last. It is among the earlier ones, and in the settings file, only when everybody may read it.
    pub fn keep_text(app: &mut App, text: impl Into<Guarded<String>>) {
        let last = text.into();
        let had_guarded = app.try_global::<GuardedLastText>().is_some_and(|earlier| earlier.0.is_some());
        let guarded = (!last.needs().is_empty()).then(|| last.clone());
        let is_guarded = guarded.is_some();
        app.set_global(GuardedLastText(guarded));
        if let Some(open_text) = last.into_open() {
            let texts = Self::earlier_texts(app).with_latest(&open_text);
            SettingsRegistry::set(app, &EARLIER_TEXTS, texts);
        }
        if is_guarded || had_guarded {
            // Whoever shows the last search follows the settings, and here it changed without them.
            SettingsRegistry::notify(SettingsRegistry::store(app), app);
        }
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

/// The text that was searched for last when it is kept from AI agents, until another one is.
#[derive(Debug)]
struct GuardedLastText(Option<Guarded<String>>);

impl Global for GuardedLastText {}

/// The last message that a search has shown in the status bar, until it is taken back.
#[derive(Default)]
struct SearchMessage(Option<String>);

impl Global for SearchMessage {}
