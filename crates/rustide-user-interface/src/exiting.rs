//! The one way out of Rustide.

use gpui::App;

/// Quits Rustide. File > Exit, closing the main window and the answers to the question before exiting all end here, once nothing unsaved would be lost
/// (EDITOR-121). What has to happen before Rustide ends belongs into this function.
pub(crate) fn exit_rustide(app: &mut App) {
    app.quit();
}
