//! The settings of Quick Find (QUICKFIND-040, QUICKFIND-043).

use gpui::App;
use rustide_user_interface::{ActiveTheme, Setting, SettingsRegistry, SharedSearch};

/// Whether the box begins with the selected text or the word at the caret (QUICKFIND-003).
pub(crate) const FILL_FROM_EDITOR: Setting<bool> = Setting {
    name: "find.fill-from-editor",
    default: true,
    description: "Whether Quick Find begins with the text that is selected in the editor, or the word at the caret.",
};

/// Whether the status bar says that a search began again at the other end.
pub(crate) const SHOW_INFORMATIONAL_MESSAGES: Setting<bool> = Setting {
    name: "find.show-informational-messages",
    default: true,
    description: "Whether the status bar says that Quick Find began again at the other end of the document.",
};

/// Whether the status bar says that nothing was found.
pub(crate) const SHOW_WARNING_MESSAGES: Setting<bool> =
    Setting { name: "find.show-warning-messages", default: true, description: "Whether the status bar says that Quick Find did not find the text." };

/// How wide the box is (QUICKFIND-054), or `None` for as narrow as it can be.
const BOX_WIDTH: Setting<Option<f32>> =
    Setting { name: "find.box-width", default: None, description: "How wide the box of Quick Find is, in pixels. It is never narrower than at first." };

/// Registers the settings, and those that Quick Find shares with other features that search.
///
/// # Errors
///
/// Returns the name of a setting that something else has registered.
pub(crate) fn register_settings(app: &mut App) -> Result<(), &'static str> {
    SharedSearch::register(app)?;
    for setting in [&FILL_FROM_EDITOR, &SHOW_INFORMATIONAL_MESSAGES, &SHOW_WARNING_MESSAGES] {
        SettingsRegistry::register(app, setting)?;
    }
    SettingsRegistry::register(app, &BOX_WIDTH)
}

/// Returns how wide the box is where there is room, in logical pixels.
pub(crate) fn box_width(app: &App) -> f32 {
    let narrowest = ActiveTheme::of(app).metrics.find_box_width.get();
    SettingsRegistry::get(app, &BOX_WIDTH).filter(|width| width.is_finite()).map_or(narrowest, |width| width.max(narrowest))
}

/// Keeps `width` as that of every box.
pub(crate) fn keep_box_width(app: &mut App, width: f32) {
    SettingsRegistry::set(app, &BOX_WIDTH, Some(width));
}
