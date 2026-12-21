//! The page Text Editor > C# > Advanced of the options window (OPTCSHARP-004), which has settings of several features.

use gpui::App;
use rustide_commands::{CommandError, CommandId};
use rustide_user_interface::{GroupPlace, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, Setting, register_options_page};

use crate::{
    inheritance_margin::{COMBINE_INHERITANCE_MARGIN_WITH_INDICATOR_MARGIN, INCLUDE_GLOBAL_IMPORTS_IN_INHERITANCE_MARGIN, SHOW_INHERITANCE_MARGIN},
    symbol_highlights::HIGHLIGHT_SYMBOL,
    symbol_information::SHOW_REMARKS,
};

/// The page of the options window.
const ADVANCED_PAGE: OptionsEntry = OptionsEntry {
    id: "text-editor.c-sharp.advanced",
    name: "Advanced",
    parent: Some("text-editor.c-sharp"),
    place: Some(GroupPlace::new(400)),
    search_words: &["highlight", "references", "remarks", "inheritance", "margin"],
};

/// One group of the page: its heading and the settings in it, each with its label on the page.
struct OptionGroup {
    /// The heading of the group.
    heading: &'static str,
    /// The settings in the group, in order, each with its label.
    items: &'static [(&'static Setting<bool>, &'static str)],
}

/// The groups of the page in its order. The features register the settings themselves.
const GROUPS: [OptionGroup; 3] = [
    OptionGroup { heading: "Highlighting", items: &[(&HIGHLIGHT_SYMBOL, "Highlight references to symbol under cursor")] },
    OptionGroup { heading: "Editor Help", items: &[(&SHOW_REMARKS, "Show remarks in Quick Info")] },
    OptionGroup {
        heading: "Inheritance Margin",
        items: &[
            (&SHOW_INHERITANCE_MARGIN, "Show inheritance margin"),
            (&COMBINE_INHERITANCE_MARGIN_WITH_INDICATOR_MARGIN, "Combine inheritance margin with indicator margin"),
            (&INCLUDE_GLOBAL_IMPORTS_IN_INHERITANCE_MARGIN, "Include global imports"),
        ],
    },
];

/// Registers the page.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_csharp_options(app: &mut App) -> Result<(), CommandError> {
    let contents = GROUPS
        .iter()
        .map(|group| {
            let items =
                group.items.iter().map(|&(setting, label)| OptionsItem::Setting(OptionsSetting::check_box(setting, label).harmless_for_agents())).collect();
            OptionsItem::Group { heading: Some(OptionsHeading::Text(group.heading)), items }
        })
        .collect();
    let duplicate = |_| CommandError::DuplicateId { id: CommandId::new(ADVANCED_PAGE.id) };
    register_options_page(app, OptionsPage { entry: ADVANCED_PAGE, contents }).map_err(duplicate)
}
