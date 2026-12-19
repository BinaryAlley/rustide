//! The settings of Git.

use gpui::App;
use rustide_user_interface::{Setting, SettingsRegistry};

/// Whether Commit All commits the files that Git does not know yet as well (GITCHANGES-036).
pub const COMMIT_ALL_INCLUDES_NEW_FILES: Setting<bool> = Setting {
    name: "git.commit-all-includes-new-files",
    default: true,
    description: "Commit All also commits new files that were never staged. When this is off, new files have to be staged first.",
};

/// Whether Rustide asks what to do with unsaved changes before Git reads the files, or saves them without asking (GITBASE-053). It is for the user only,
/// because it switches off a question.
pub const ASK_BEFORE_USING_UNSAVED_FILES: Setting<bool> = Setting {
    name: "git.ask-before-using-unsaved-files",
    default: true,
    description: "Ask before staging or committing files that have unsaved changes in the editor. When this is off, they are saved without asking.",
};

/// Registers the settings of this file.
pub(crate) fn register_git_settings(app: &mut App) {
    for setting in [COMMIT_ALL_INCLUDES_NEW_FILES, ASK_BEFORE_USING_UNSAVED_FILES] {
        if let Err(name) = SettingsRegistry::register(app, &setting) {
            tracing::warn!(name, "a setting of Git is already registered");
        }
    }
}
