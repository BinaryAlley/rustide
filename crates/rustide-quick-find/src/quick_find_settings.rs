//! The settings that only Quick Find has (QUICKFIND-040, QUICKFIND-054).

use gpui::App;
use rustide_user_interface::{ActiveTheme, NewText, Setting, SettingsRegistry, SharedSearch};

/// How wide the box is (QUICKFIND-054), or `None` for as narrow as it can be.
const BOX_WIDTH: Setting<Option<f32>> =
    Setting { name: "find.box-width", default: None, description: "How wide the box of Quick Find is, in pixels. It is never narrower than at first." };

/// Whether a box that opens while several lines are selected searches only in them (QUICKFIND-030).
pub(crate) const LIMIT_TO_SELECTION: Setting<bool> = Setting {
    name: "find.limit-to-selection",
    default: true,
    description: "Whether Quick Find searches only in what is selected when it is opened while several lines are.",
};

/// Registers the settings, and those that Quick Find shares with other features that search.
///
/// # Errors
///
/// Returns the name of a setting that something else has registered.
pub(crate) fn register_settings(app: &mut App) -> Result<(), &'static str> {
    SharedSearch::register(app)?;
    NewText::register(app)?;
    SettingsRegistry::register(app, &BOX_WIDTH)?;
    SettingsRegistry::register(app, &LIMIT_TO_SELECTION)
}

/// Returns whether a box that opens searches only in the lines that are selected.
pub(crate) fn limits_to_selection(app: &App) -> bool {
    SettingsRegistry::get(app, &LIMIT_TO_SELECTION)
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
