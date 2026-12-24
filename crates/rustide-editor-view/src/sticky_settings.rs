//! The settings of sticky scroll (STICKY-030 to STICKY-032).

use gpui::App;
use rustide_commands::{CommandError, CommandId};
use rustide_user_interface::{OptionsChoice, Setting, SettingsRegistry};

/// Whether the first lines of the blocks around the text in view stay at the top of the editor.
pub(crate) const STICKY_SCROLL: Setting<bool> = Setting {
    name: "editor.sticky-scroll",
    default: false,
    description: "Whether the first lines of the blocks around the text in view, such as its namespace, type and method, stay at the top of the text editor.",
};

/// How many of them stay at most.
pub(crate) const MAXIMUM_STICKY_LINES: Setting<StickyLineCount> = Setting {
    name: "editor.maximum-sticky-lines",
    default: StickyLineCount::DEFAULT,
    description: "How many lines stay at the top of the text editor at most, from 1 to 100. They never take more than half of the text area.",
};

/// Which of them stay when there are more.
pub(crate) const STICKY_LINES_TO_PREFER: Setting<StickyLinePreference> = Setting {
    name: "editor.sticky-lines-to-prefer",
    default: StickyLinePreference::Inner,
    description: "Which lines stay at the top of the text editor when there are more than the maximum: outer for those of the outermost blocks, or inner.",
};

/// What the options window calls the values of [`STICKY_LINES_TO_PREFER`].
pub(crate) const PREFERENCE_CHOICES: [OptionsChoice; 2] =
    [OptionsChoice { value: "outer", name: "Prefer outer scopes" }, OptionsChoice { value: "inner", name: "Prefer inner scopes" }];

/// Which lines stay when there are more than the maximum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum StickyLinePreference {
    /// Those of the outermost blocks.
    Outer,
    /// Those of the innermost blocks.
    #[default]
    Inner,
}

/// How many lines stay at most: 1 to 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub(crate) struct StickyLineCount(u8);

impl StickyLineCount {
    /// What holds until the user chooses something.
    pub(crate) const DEFAULT: Self = Self(5);

    /// Returns the number.
    pub(crate) fn get(self) -> usize {
        self.0.into()
    }
}

impl From<StickyLineCount> for u8 {
    fn from(count: StickyLineCount) -> Self {
        count.0
    }
}

impl TryFrom<u8> for StickyLineCount {
    type Error = String;

    fn try_from(count: u8) -> Result<Self, Self::Error> {
        if (1..=100).contains(&count) { Ok(Self(count)) } else { Err(format!("{count} is not from 1 to 100")) }
    }
}

/// What the settings say about the lines that stay while there are any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StickySettings {
    /// How many stay at most.
    pub(crate) maximum: StickyLineCount,
    /// Which of too many stay.
    pub(crate) preferred: StickyLinePreference,
}

impl StickySettings {
    /// Returns what the settings of `app` say now.
    pub(crate) fn read(app: &App) -> Self {
        Self { maximum: SettingsRegistry::get(app, &MAXIMUM_STICKY_LINES), preferred: SettingsRegistry::get(app, &STICKY_LINES_TO_PREFER) }
    }
}

/// Registers the settings beside [`STICKY_SCROLL`], which is registered with the other switches.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_sticky_settings(app: &mut App) -> Result<(), CommandError> {
    SettingsRegistry::register(app, &MAXIMUM_STICKY_LINES)
        .and_then(|()| SettingsRegistry::register(app, &STICKY_LINES_TO_PREFER))
        .map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })
}
