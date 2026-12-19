//! The settings of the mode completion lists open in (COMPLETION-080).

use gpui::App;
use rustide_commands::{CommandError, CommandId};
use rustide_editor::CompletionMode;
use rustide_user_interface::{Setting, SettingsRegistry};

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

/// Registers the settings of the mode completion lists open in.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_completion_settings(app: &mut App) -> Result<(), CommandError> {
    let duplicate = |name| CommandError::DuplicateId { id: CommandId::new(name) };
    SettingsRegistry::register(app, &DEFAULT_COMPLETION_MODE).map_err(duplicate)?;
    SettingsRegistry::register(app, &LAST_COMPLETION_MODE).map_err(duplicate)
}
