//! The [`EmbeddedColoring`] type, and the settings that hold the user's choice.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::App;
use rustide_user_interface::{Setting, SettingsRegistry};

/// Whether the parts of regular expressions in strings are colored (SYNTAX-091).
pub(crate) const COLORIZE_REGULAR_EXPRESSIONS: Setting<bool> = Setting {
    name: "csharp.colorize-regular-expressions",
    default: true,
    description: "Whether the parts of regular expressions in C# strings are colored. Otherwise they look like any other string.",
};

/// Whether the parts of JSON in strings are colored (SYNTAX-091).
pub(crate) const COLORIZE_JSON_STRINGS: Setting<bool> = Setting {
    name: "csharp.colorize-json-strings",
    default: true,
    description: "Whether the parts of JSON in C# strings are colored. Otherwise they look like any other string.",
};

/// Which languages inside of C# strings are colored. All documents of a [`crate::CSharpLanguageService`] share one, so that a change of the settings reaches
/// the next request of each of them.
#[derive(Debug)]
pub(crate) struct EmbeddedColoring {
    /// Whether the parts of regular expressions are colored.
    regular_expressions: AtomicBool,
    /// Whether the parts of JSON are colored.
    json: AtomicBool,
}

impl EmbeddedColoring {
    /// Returns whether the parts of regular expressions are colored.
    pub(crate) fn colors_regular_expressions(&self) -> bool {
        self.regular_expressions.load(Ordering::Relaxed)
    }

    /// Returns whether the parts of JSON are colored.
    pub(crate) fn colors_json(&self) -> bool {
        self.json.load(Ordering::Relaxed)
    }

    /// Takes over what the settings of `app` say. Returns whether that is something else than before.
    pub(crate) fn follow_settings(&self, app: &App) -> bool {
        let regular_expressions = SettingsRegistry::get(app, &COLORIZE_REGULAR_EXPRESSIONS);
        let json = SettingsRegistry::get(app, &COLORIZE_JSON_STRINGS);
        let has_changed =
            [self.regular_expressions.swap(regular_expressions, Ordering::Relaxed) != regular_expressions, self.json.swap(json, Ordering::Relaxed) != json];
        has_changed.contains(&true)
    }
}

impl Default for EmbeddedColoring {
    /// Returns that both are colored, as the settings say unless the user has changed them.
    fn default() -> Self {
        Self { regular_expressions: AtomicBool::new(COLORIZE_REGULAR_EXPRESSIONS.default), json: AtomicBool::new(COLORIZE_JSON_STRINGS.default) }
    }
}
