//! The settings of the completion list: the mode it opens in (COMPLETION-080), and what it shows, which has a page of the options window (OPTCSHARP-012).

use gpui::App;
use rustide_commands::{CommandError, CommandId};
use rustide_editor::CompletionMode;
use rustide_user_interface::{
    GroupPlace, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, Setting, SettingsRegistry, register_options_page,
};

/// The mode completion lists open in when Rustide starts.
pub(crate) const DEFAULT_COMPLETION_MODE: Setting<DefaultCompletionMode> = Setting {
    name: "completion-list.default-mode",
    default: DefaultCompletionMode::Automatic,
    description: "In which mode completion lists open when Rustide starts: automatic, where punctuation and Enter commit; tab-only, where only Tab does; or last-used.",
};

/// The mode completion lists opened in when Rustide was closed. It is written only while [`DefaultCompletionMode::LastUsed`] is chosen.
pub(crate) const LAST_COMPLETION_MODE: Setting<CompletionMode> = Setting {
    name: "completion-list.last-mode",
    default: CompletionMode::Completion,
    description: "The mode completion lists opened in when Rustide was last closed, completion or suggestion, kept for the default mode last-used.",
};

/// Whether deleting a character opens a completion list (COMPLETION-012).
pub(crate) const SHOW_AFTER_DELETING: Setting<bool> = Setting {
    name: "completion-list.show-after-deleting",
    default: false,
    description: "Whether deleting a character beside or in a word opens the completion list for what is left of the word.",
};

/// Whether completion lists offer the items of namespaces that the file does not import (COMPLETION-162).
pub(crate) const SHOW_UNIMPORTED_ITEMS: Setting<bool> = Setting {
    name: "completion-list.show-unimported-items",
    default: true,
    description: "Whether completion lists open with the items of namespaces that the file does not import. The expander of the open list still turns them on and off.",
};

/// Whether completion lists have the bar with the filter buttons (COMPLETION-165).
pub(crate) const SHOW_ITEM_FILTERS: Setting<bool> = Setting {
    name: "completion-list.show-item-filters",
    default: true,
    description: "Whether completion lists have a bar with buttons that filter the items by their kind. Without it the keys of the buttons still work.",
};

/// The page Text Editor > C# > Completion List of the options window.
const COMPLETION_PAGE: OptionsEntry = OptionsEntry {
    id: "text-editor.c-sharp.completion-list",
    name: "Completion List",
    parent: Some("text-editor.c-sharp"),
    place: Some(GroupPlace::new(600)),
    search_words: &["completion", "filters", "namespaces"],
};

/// In which mode completion lists open when Rustide starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum DefaultCompletionMode {
    /// Completion mode.
    #[default]
    Automatic,
    /// Suggestion mode.
    TabOnly,
    /// The mode in use when Rustide was last closed.
    LastUsed,
}

impl DefaultCompletionMode {
    /// Returns the mode lists open in when Rustide starts with this choice.
    pub(crate) fn starting_mode(self, app: &App) -> CompletionMode {
        match self {
            Self::Automatic => CompletionMode::Completion,
            Self::TabOnly => CompletionMode::Suggestion,
            Self::LastUsed => SettingsRegistry::get(app, &LAST_COMPLETION_MODE),
        }
    }
}

/// Registers the settings of the completion list and their page of the options window.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them or the page is already registered.
pub(crate) fn register_completion_settings(app: &mut App) -> Result<(), CommandError> {
    let duplicate = |name| CommandError::DuplicateId { id: CommandId::new(name) };
    SettingsRegistry::register(app, &DEFAULT_COMPLETION_MODE).map_err(duplicate)?;
    SettingsRegistry::register(app, &LAST_COMPLETION_MODE).map_err(duplicate)?;
    SettingsRegistry::register(app, &SHOW_AFTER_DELETING).map_err(duplicate)?;
    SettingsRegistry::register(app, &SHOW_ITEM_FILTERS).map_err(duplicate)?;
    SettingsRegistry::register(app, &SHOW_UNIMPORTED_ITEMS).map_err(duplicate)?;
    let items = [
        (&SHOW_AFTER_DELETING, "Show completion list after a character is deleted"),
        (&SHOW_ITEM_FILTERS, "Show completion item filters"),
        (&SHOW_UNIMPORTED_ITEMS, "Show items from unimported namespaces"),
    ]
    .map(|(setting, label)| OptionsItem::Setting(OptionsSetting::check_box(setting, label).harmless_for_agents()))
    .into();
    let contents = vec![OptionsItem::Group { heading: Some(OptionsHeading::Text("Completion")), items }];
    register_options_page(app, OptionsPage { entry: COMPLETION_PAGE, contents })
        .map_err(|_| CommandError::DuplicateId { id: CommandId::new(COMPLETION_PAGE.id) })
}
