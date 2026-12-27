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

/// Whether the Git Changes window and the tab of two commits show their files as a list with Name and Path columns instead of a tree (GITCHANGES-080,
/// GITCHANGES-081, COMPARE-078).
pub const CHANGES_LIST_VIEW: Setting<bool> = Setting {
    name: "git.changes-list-view",
    default: false,
    description: "Show the files of the Git Changes window and of two compared commits or branches as a list with Name and Path columns instead of a tree.",
};

/// Whether a double click or Enter on a changed file opens it, instead of comparing it with its unmodified version (GITCHANGES-054, GITCHANGES-080).
pub const OPEN_FILE_AS_DEFAULT_ACTION: Setting<bool> = Setting {
    name: "git.open-file-as-default-action",
    default: false,
    description: "Open a changed file when it is double-clicked in the Git Changes window. When this is off, it is compared with its unmodified version.",
};

/// Whether the filter box of the Git Changes window and of the tab of two commits is shown (GITCHANGES-080, GITCHANGES-082, COMPARE-078).
pub const CHANGES_FILTER_SHOWN: Setting<bool> = Setting {
    name: "git.changes-filter-shown",
    default: false,
    description: "Show the filter box of the Git Changes window and of two compared commits or branches.",
};

/// Whether a merge makes its commit by itself when it has no conflict (GITBRANCH-060). It is the default of the check box of the Merge branches dialog.
pub const COMMIT_CHANGES_AFTER_MERGE: Setting<bool> = Setting {
    name: "git.commit-changes-after-merge",
    default: true,
    description: "Whether merging a branch into the current one makes a merge commit by itself when there is no conflict.",
};

/// Whether force push is allowed (GITREMOTE-043). While it is off, the command `git.force-push` is disabled and the Push failed dialog offers no Force Push.
pub const ALLOW_FORCE_PUSH: Setting<bool> = Setting {
    name: "git.allow-force-push",
    default: false,
    description: "Allow forcing a push to a server branch, replacing commits there. Rustide still asks before each force push.",
};

/// Whether two branches are compared from where they parted, or else directly (COMPARE-074, COMPARE-090). Its name is that of the other settings of
/// comparisons.
pub const BRANCHES_FROM_MERGE_BASE: Setting<bool> = Setting {
    name: "comparison.branches-from-merge-base",
    default: false,
    description: "Compare two branches from the commit at which they parted, so that only what the second one changed shows. When this is off, they are compared directly.",
};

/// Whether the Fetch button beside the branch box is shown (GITREMOTE-002).
pub const SHOW_TOOLBAR_FETCH: Setting<bool> =
    Setting { name: "git.show-toolbar-fetch", default: true, description: "Show the Fetch button beside the branch box of the Git Changes window." };

/// Whether the Pull button beside the branch box is shown (GITREMOTE-002).
pub const SHOW_TOOLBAR_PULL: Setting<bool> =
    Setting { name: "git.show-toolbar-pull", default: true, description: "Show the Pull button beside the branch box of the Git Changes window." };

/// Whether the Push button beside the branch box is shown (GITREMOTE-002).
pub const SHOW_TOOLBAR_PUSH: Setting<bool> =
    Setting { name: "git.show-toolbar-push", default: true, description: "Show the Push button beside the branch box of the Git Changes window." };

/// Whether the Sync button beside the branch box is shown (GITREMOTE-002).
pub const SHOW_TOOLBAR_SYNC: Setting<bool> =
    Setting { name: "git.show-toolbar-sync", default: true, description: "Show the Sync button beside the branch box of the Git Changes window." };
/// Whether a double click or Enter on a branch in the Git Repository window checks it out (GITHISTORY-017). It is for the user only, because off protects
/// from switching branches by a slip (OPTIONS-081).
pub const CHECK_OUT_BRANCHES_WITH_DOUBLE_CLICK_OR_ENTER: Setting<bool> = Setting {
    name: "git.check-out-branches-with-double-click-or-enter",
    default: false,
    description: "Check out a branch when it is double-clicked or Enter is pressed on it in the Git Repository window. This is for the user only.",
};

/// Whether pictures of commit authors are downloaded for the Git Repository window (GITHISTORY-035). The operator's product shows them, so they are on by
/// default; when off, authors show circles with their initials.
pub const DOWNLOAD_AUTHOR_IMAGES: Setting<bool> = Setting {
    name: "git.download-author-images",
    default: true,
    description: "Download author pictures from GitHub and Gravatar in the Git Repository window. For other addresses, GitHub is asked about the commit first when a remote is on github.com. Off shows initials.",
};

/// Whether the Git Repository window is restored when Rustide starts (GITHISTORY-004).
pub const RESTORE_GIT_REPOSITORY_WINDOW: Setting<bool> = Setting {
    name: "git.restore-git-repository-window",
    default: false,
    description: "Restore the Git Repository window on restart when it was open and the user wants that. Off by default.",
};

/// Registers the settings of this file.
pub(crate) fn register_git_settings(app: &mut App) {
    for setting in [
        COMMIT_ALL_INCLUDES_NEW_FILES,
        ASK_BEFORE_USING_UNSAVED_FILES,
        CHANGES_LIST_VIEW,
        OPEN_FILE_AS_DEFAULT_ACTION,
        CHANGES_FILTER_SHOWN,
        COMMIT_CHANGES_AFTER_MERGE,
        ALLOW_FORCE_PUSH,
        SHOW_TOOLBAR_FETCH,
        SHOW_TOOLBAR_PULL,
        SHOW_TOOLBAR_PUSH,
        SHOW_TOOLBAR_SYNC,
        BRANCHES_FROM_MERGE_BASE,
        CHECK_OUT_BRANCHES_WITH_DOUBLE_CLICK_OR_ENTER,
        DOWNLOAD_AUTHOR_IMAGES,
        RESTORE_GIT_REPOSITORY_WINDOW,
    ] {
        if let Err(name) = SettingsRegistry::register(app, &setting) {
            tracing::warn!(name, "a setting of Git is already registered");
        }
    }
}
