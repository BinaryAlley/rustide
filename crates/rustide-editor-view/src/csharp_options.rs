//! The page Text Editor > C# > Advanced of the options window (OPTCSHARP-004), which has settings of several features.

use gpui::App;
use rustide_commands::{CommandError, CommandId};
use rustide_user_interface::{GroupPlace, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, Setting, register_options_page};

use crate::{symbol_highlights::HIGHLIGHT_SYMBOL, symbol_information::SHOW_REMARKS};

/// The page of the options window.
const ADVANCED_PAGE: OptionsEntry = OptionsEntry {
    id: "text-editor.c-sharp.advanced",
    name: "Advanced",
    parent: Some("text-editor.c-sharp"),
    place: Some(GroupPlace::new(400)),
    search_words: &["highlight", "references", "remarks"],
};

/// The groups of the page in its order, each with the setting in it and that one's label. The features register the settings themselves.
const GROUPS: [(&str, &Setting<bool>, &str); 2] =
    [("Highlighting", &HIGHLIGHT_SYMBOL, "Highlight references to symbol under cursor"), ("Editor Help", &SHOW_REMARKS, "Show remarks in Quick Info")];

/// Registers the page.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_csharp_options(app: &mut App) -> Result<(), CommandError> {
    let group = |(heading, setting, label): (&'static str, &'static Setting<bool>, &'static str)| {
        let items = vec![OptionsItem::Setting(OptionsSetting::check_box(setting, label).harmless_for_agents())];
        OptionsItem::Group { heading: Some(OptionsHeading::Text(heading)), items }
    };
    let contents = GROUPS.into_iter().map(group).collect();
    let duplicate = |_| CommandError::DuplicateId { id: CommandId::new(ADVANCED_PAGE.id) };
    register_options_page(app, OptionsPage { entry: ADVANCED_PAGE, contents }).map_err(duplicate)
}
