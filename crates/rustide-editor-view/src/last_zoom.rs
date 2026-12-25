//! The zoom that the user set last, at which documents open (EDITOR-139 to EDITOR-141).

use gpui::App;
use rustide_commands::CommandOrigin;
use rustide_editor::ZoomLevel;
use rustide_user_interface::{CommandDispatcher, Setting, SettingsRegistry};

/// The zoom that the user set last. It is on no page of the options window: it changes where the user zooms.
pub(crate) const LAST_ZOOM: Setting<ZoomLevel> = Setting {
    name: "editor.last-zoom",
    default: ZoomLevel::NORMAL,
    description: "The zoom that the user set last in an editor, in percent, from 20 to 400. Documents open at it.",
};

/// Keeps `zoom`, which the editor of a document has just got, for the documents that are opened from now on, unless an AI agent zoomed: that changes the
/// editor and nothing else (EDITOR-140). The settings write their file later, in the background, once for steps that follow each other quickly.
pub(crate) fn remember_zoom(app: &mut App, zoom: ZoomLevel) {
    if !matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
        SettingsRegistry::set(app, &LAST_ZOOM, zoom);
    }
}
