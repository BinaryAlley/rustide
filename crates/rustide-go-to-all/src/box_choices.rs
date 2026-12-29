//! The [`BoxChoices`] type, and the settings that keep it (GOTOALL-018).

use gpui::App;
use rustide_text_search::{SearchOption, TextQuery};
use rustide_user_interface::{Setting, SettingsRegistry};

use crate::{search_filter::SearchFilter, search_scope::SearchScope};

/// Whether the preview is shown.
const SHOW_PREVIEW: Setting<bool> =
    Setting { name: "go-to-all.show-preview", default: true, description: "Whether Go To All shows the place of the selected result in a preview." };

/// Whether the text is a regular expression.
const USE_REGULAR_EXPRESSION: Setting<bool> = Setting {
    name: "go-to-all.use-regular-expression",
    default: false,
    description: "Whether Go To All takes the text as a regular expression when it looks only for lines of text.",
};

/// Whether only whole words match.
const MATCH_WHOLE_WORD: Setting<bool> = Setting {
    name: "go-to-all.match-whole-word",
    default: false,
    description: "Whether Go To All finds only whole words when it looks only for lines of text.",
};

/// Whether capitals matter.
const MATCH_CASE: Setting<bool> = Setting {
    name: "go-to-all.match-case",
    default: false,
    description: "Whether Go To All tells upper from lower case when it looks only for lines of text.",
};

/// Where the box looks without a filter.
const SCOPE: Setting<SearchScope> =
    scope_setting("go-to-all.scope", "Where Go To All looks without a filter: entire-solution, current-project or current-document.");

/// Where it looks for files.
const SCOPE_OF_FILES: Setting<SearchScope> =
    scope_setting("go-to-all.scope-of-files", "Where Go To All looks for files: entire-solution, current-project or current-document.");

/// Where it looks for types.
const SCOPE_OF_TYPES: Setting<SearchScope> =
    scope_setting("go-to-all.scope-of-types", "Where Go To All looks for types: entire-solution, current-project or current-document.");

/// Where it looks for members.
const SCOPE_OF_MEMBERS: Setting<SearchScope> =
    scope_setting("go-to-all.scope-of-members", "Where Go To All looks for members: entire-solution, current-project or current-document.");

/// Where it looks for lines of text.
const SCOPE_OF_TEXT: Setting<SearchScope> =
    scope_setting("go-to-all.scope-of-text", "Where Go To All looks for lines of text: entire-solution, current-project or current-document.");

/// Where it looks for the files that were open last.
const SCOPE_OF_RECENT_FILES: Setting<SearchScope> = scope_setting(
    "go-to-all.scope-of-recent-files",
    "Where Go To All looks for the files that were open last: entire-solution, current-project or current-document.",
);

/// Where it looks for types and members together.
const SCOPE_OF_SYMBOLS: Setting<SearchScope> =
    scope_setting("go-to-all.scope-of-symbols", "Where Go To All looks for types and members together: entire-solution, current-project or current-document.");

/// Every scope setting with its filter.
const SCOPES: [(Option<SearchFilter>, &Setting<SearchScope>); 7] = [
    (None, &SCOPE),
    (Some(SearchFilter::Files), &SCOPE_OF_FILES),
    (Some(SearchFilter::Types), &SCOPE_OF_TYPES),
    (Some(SearchFilter::Members), &SCOPE_OF_MEMBERS),
    (Some(SearchFilter::Text), &SCOPE_OF_TEXT),
    (Some(SearchFilter::RecentFiles), &SCOPE_OF_RECENT_FILES),
    (Some(SearchFilter::Symbols), &SCOPE_OF_SYMBOLS),
];

/// Returns the setting `name` for a scope, which is the entire solution until the user chooses another.
const fn scope_setting(name: &'static str, description: &'static str) -> Setting<SearchScope> {
    Setting { name, default: SearchScope::EntireSolution, description }
}

/// What the box is set to: the preview, the scope of each filter and the options for text. A person's choices are kept as settings, and an agent's hold only
/// for its own search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BoxChoices {
    /// Whether the preview is shown.
    pub(crate) shows_preview: bool,
    /// The options, without a text.
    options: TextQuery,
    /// The scope of each filter.
    scopes: [(Option<SearchFilter>, SearchScope); 7],
}

impl BoxChoices {
    /// Registers the settings.
    ///
    /// # Errors
    ///
    /// Returns the name of a setting that is registered already.
    pub(crate) fn register_settings(app: &mut App) -> Result<(), &'static str> {
        for setting in [&SHOW_PREVIEW, &USE_REGULAR_EXPRESSION, &MATCH_WHOLE_WORD, &MATCH_CASE] {
            SettingsRegistry::register(app, setting)?;
        }
        SCOPES.iter().try_for_each(|(_, setting)| SettingsRegistry::register(app, setting))
    }

    /// Returns what the user chose last.
    pub(crate) fn chosen_last(app: &App) -> Self {
        Self {
            shows_preview: SettingsRegistry::get(app, &SHOW_PREVIEW),
            options: TextQuery {
                text: String::new(),
                should_match_case: SettingsRegistry::get(app, &MATCH_CASE),
                should_match_whole_word: SettingsRegistry::get(app, &MATCH_WHOLE_WORD),
                should_use_expressions: SettingsRegistry::get(app, &USE_REGULAR_EXPRESSION),
            },
            scopes: SCOPES.map(|(filter, setting)| (filter, SettingsRegistry::get(app, setting))),
        }
    }

    /// Keeps the choices as those of the user.
    pub(crate) fn keep(&self, app: &mut App) {
        let options = &self.options;
        let switches = [
            (&SHOW_PREVIEW, self.shows_preview),
            (&USE_REGULAR_EXPRESSION, options.should_use_expressions),
            (&MATCH_WHOLE_WORD, options.should_match_whole_word),
            (&MATCH_CASE, options.should_match_case),
        ];
        for (setting, is_on) in switches {
            if SettingsRegistry::get(app, setting) != is_on {
                SettingsRegistry::set(app, setting, is_on);
            }
        }
        for ((_, scope), (_, setting)) in self.scopes.iter().zip(SCOPES) {
            if SettingsRegistry::get(app, setting) != *scope {
                SettingsRegistry::set(app, setting, *scope);
            }
        }
    }

    /// Returns where `filter` looks.
    pub(crate) fn scope(&self, filter: Option<SearchFilter>) -> SearchScope {
        self.scopes.iter().find(|(known, _)| *known == filter).map_or(SearchScope::EntireSolution, |(_, scope)| *scope)
    }

    /// Lets `filter` look in `scope`.
    pub(crate) fn set_scope(&mut self, filter: Option<SearchFilter>, scope: SearchScope) {
        for known in self.scopes.iter_mut().filter(|(known, _)| *known == filter) {
            known.1 = scope;
        }
    }

    /// Returns whether `option` is on.
    pub(crate) const fn is_on(&self, option: SearchOption) -> bool {
        match option {
            SearchOption::MatchCase => self.options.should_match_case,
            SearchOption::MatchWholeWord => self.options.should_match_whole_word,
            SearchOption::UseRegularExpressions => self.options.should_use_expressions,
        }
    }

    /// Turns `option` on or off.
    pub(crate) const fn toggle(&mut self, option: SearchOption) {
        let switch = match option {
            SearchOption::MatchCase => &mut self.options.should_match_case,
            SearchOption::MatchWholeWord => &mut self.options.should_match_whole_word,
            SearchOption::UseRegularExpressions => &mut self.options.should_use_expressions,
        };
        *switch = !*switch;
    }

    /// Returns the search for the lines with `text`. The options count only with the filter for text (GOTOALL-008).
    pub(crate) fn text_query(&self, filter: Option<SearchFilter>, text: String) -> TextQuery {
        if filter == Some(SearchFilter::Text) {
            TextQuery { text, ..self.options.clone() }
        } else {
            TextQuery { text, should_match_case: false, should_match_whole_word: false, should_use_expressions: false }
        }
    }
}
