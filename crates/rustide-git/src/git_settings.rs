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

/// Whether the sections of the Git Changes window show their files as a list with Name and Path columns instead of a tree (GITCHANGES-080, GITCHANGES-081).
pub const CHANGES_LIST_VIEW: Setting<bool> = Setting {
    name: "git.changes-list-view",
    default: false,
    description: "Show the files of the Git Changes window as a list with Name and Path columns instead of a tree.",
};

/// Whether the filter box of the sections of the Git Changes window is shown (GITCHANGES-080, GITCHANGES-082).
pub const CHANGES_FILTER_SHOWN: Setting<bool> =
    Setting { name: "git.changes-filter-shown", default: false, description: "Show the filter box of the Git Changes window." };

/// Whether a merge makes its commit by itself when it has no conflict (GITBRANCH-060). It is the default of the check box of the Merge branches dialog.
pub const COMMIT_CHANGES_AFTER_MERGE: Setting<bool> = Setting {
    name: "git.commit-changes-after-merge",
    default: true,
    description: "Whether merging a branch into the current one makes a merge commit by itself when there is no conflict.",
};

/// Registers the settings of this file.
pub(crate) fn register_git_settings(app: &mut App) {
    for setting in [COMMIT_ALL_INCLUDES_NEW_FILES, ASK_BEFORE_USING_UNSAVED_FILES, CHANGES_LIST_VIEW, CHANGES_FILTER_SHOWN, COMMIT_CHANGES_AFTER_MERGE] {
        if let Err(name) = SettingsRegistry::register(app, &setting) {
            tracing::warn!(name, "a setting of Git is already registered");
        }
    }
}
