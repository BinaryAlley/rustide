//! The page Environment > Documents of the options window (specs/options/pages/environment.md, OPTENV-004).

use gpui::App;

use crate::{
    GroupPlace, OptionsEntry, OptionsItem, OptionsPage, OptionsSetting, RegistrationError, global_action_run::ASKS_ABOUT_OTHER_STEPS, register_options_page,
};

/// Registers the page with the settings of the shell that are about documents, after [`crate::register_shell_commands`] has registered those.
///
/// # Errors
///
/// Returns the error of [`register_options_page`].
pub fn register_documents_page(app: &mut App) -> Result<(), RegistrationError> {
    let entry = OptionsEntry {
        id: "environment.documents",
        name: "Documents",
        parent: Some("environment"),
        place: Some(GroupPlace::new(300)),
        search_words: &["Undo", "Redo", "Replace"],
    };
    let contents = [
        OptionsSetting::planned("Detect when file is changed outside the environment"),
        OptionsSetting::planned("Reload modified files unless there are unsaved changes"),
        OptionsSetting::planned("Allow editing of read-only files; warn when attempting to save"),
        OptionsSetting::planned("Open file using directory of currently active document"),
        OptionsSetting::planned("Check for consistent line endings on load"),
        OptionsSetting::check_box(&ASKS_ABOUT_OTHER_STEPS, "Display warning when global undo will modify edited files"),
        OptionsSetting::planned("Show Miscellaneous files in Solution Explorer"),
        OptionsSetting::planned("Items saved in the Miscellaneous files project"),
        OptionsSetting::planned("Save documents as Unicode when data cannot be saved in codepage"),
        OptionsSetting::planned("Automatically save files when Rustide is in the background"),
        OptionsSetting::planned("Save files with a specific encoding"),
    ];
    register_options_page(app, OptionsPage { entry, contents: contents.map(OptionsItem::Setting).to_vec() })
}
