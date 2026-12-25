//! The page `Environment > AutoRecover` of the options window (specs/options/pages/environment.md, OPTENV-003).

use gpui::App;

use crate::{
    GroupPlace, OptionsEntry, OptionsItem, OptionsPage, OptionsSetting, RegistrationError,
    recovery_settings::{COPY_INTERVAL, DAYS_KEPT, KEEP_UNSAVED_WORK},
    register_options_page,
};

/// Registers the page with the settings of the copies of unsaved changes, after [`crate::register_shell_commands`] has registered those.
///
/// # Errors
///
/// Returns the error of [`register_options_page`].
pub fn register_recovery_page(app: &mut App) -> Result<(), RegistrationError> {
    let entry = OptionsEntry {
        id: "environment.autorecover",
        name: "AutoRecover",
        parent: Some("environment"),
        place: Some(GroupPlace::new(200)),
        search_words: &["Crash", "Backup", "Unsaved"],
    };
    let contents = [
        OptionsSetting::check_box(&KEEP_UNSAVED_WORK, "Save AutoRecover information every:"),
        OptionsSetting::number(&COPY_INTERVAL, "Interval:").with_unit("minutes").depends_on(&KEEP_UNSAVED_WORK),
        // What was left behind is kept for these days also while nothing new is copied (RECOVER-060).
        OptionsSetting::number(&DAYS_KEPT, "Keep AutoRecover information for:").with_unit("days").indented(),
    ];
    register_options_page(app, OptionsPage { entry, contents: contents.map(OptionsItem::Setting).to_vec() })
}
