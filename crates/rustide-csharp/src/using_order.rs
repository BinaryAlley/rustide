//! The [`UsingOrder`] type, and the settings that hold the user's choice (USINGS-022).

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::App;
use rustide_user_interface::{Setting, SettingsRegistry};

/// Whether `System` and the names below it come before other using directives.
pub(crate) const SORT_SYSTEM_USINGS_FIRST: Setting<bool> = Setting {
    name: "csharp.sort-system-usings-first",
    default: true,
    description: "Whether sorting puts `System` and the names below it before other C# using directives, unless an .editorconfig file says it.",
};

/// Whether groups of using directives have an empty line between them.
pub(crate) const SEPARATE_USING_GROUPS: Setting<bool> = Setting {
    name: "csharp.separate-using-groups",
    default: false,
    description: "Whether sorting puts an empty line between groups of C# using directives, unless an .editorconfig file says it.",
};

/// In which order using directives belong. All documents of a [`crate::CSharpLanguageService`] share one, so that a change of the settings holds for the
/// next request of each of them.
#[derive(Debug)]
pub(crate) struct UsingOrder {
    /// What [`SORT_SYSTEM_USINGS_FIRST`] says.
    system_first: AtomicBool,
    /// What [`SEPARATE_USING_GROUPS`] says.
    separate_groups: AtomicBool,
}

impl UsingOrder {
    /// Returns whether `System` comes first.
    pub(crate) fn puts_system_first(&self) -> bool {
        self.system_first.load(Ordering::Relaxed)
    }

    /// Returns whether groups have an empty line between them.
    pub(crate) fn separates_groups(&self) -> bool {
        self.separate_groups.load(Ordering::Relaxed)
    }

    /// Takes over what the settings of `app` say.
    pub(crate) fn follow_settings(&self, app: &App) {
        self.system_first.store(SettingsRegistry::get(app, &SORT_SYSTEM_USINGS_FIRST), Ordering::Relaxed);
        self.separate_groups.store(SettingsRegistry::get(app, &SEPARATE_USING_GROUPS), Ordering::Relaxed);
    }
}

impl Default for UsingOrder {
    /// Returns what the settings say unless the user has changed them.
    fn default() -> Self {
        Self { system_first: AtomicBool::new(SORT_SYSTEM_USINGS_FIRST.default), separate_groups: AtomicBool::new(SEPARATE_USING_GROUPS.default) }
    }
}
