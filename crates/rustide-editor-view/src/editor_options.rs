//! The Text Editor > General page of the options window (OPTEDITOR-001), with the settings of the editor that are shown there.

use gpui::App;
use rustide_commands::{CommandError, CommandId};
use rustide_user_interface::{GroupPlace, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, register_options_page};

use crate::{peek_definition::OPEN_DEFINITION_IN_PEEK_VIEW, selected_text::SHOW_SELECTION_MATCHES, symbol_navigation::ENABLE_GO_TO_DEFINITION_ON_CLICK};

/// The page of the options window.
const GENERAL_PAGE: OptionsEntry = OptionsEntry {
    id: "text-editor.general",
    name: "General",
    parent: Some("text-editor"),
    place: Some(GroupPlace::new(100)),
    search_words: &["highlight", "selection", "mouse", "click", "definition", "peek"],
};

/// Registers the page.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_editor_options(app: &mut App) -> Result<(), CommandError> {
    let settings = vec![
        OptionsItem::Group {
            heading: Some(OptionsHeading::Text("Settings")),
            items: vec![
                OptionsItem::Setting(
                    OptionsSetting::check_box(&ENABLE_GO_TO_DEFINITION_ON_CLICK, "Enable mouse click to perform Go to Definition").harmless_for_agents(),
                ),
                OptionsItem::Setting(OptionsSetting::check_box(&OPEN_DEFINITION_IN_PEEK_VIEW, "Open definition in peek view").harmless_for_agents()),
            ],
        },
        OptionsItem::Group {
            heading: Some(OptionsHeading::Text("Display")),
            items: vec![OptionsItem::Setting(OptionsSetting::check_box(&SHOW_SELECTION_MATCHES, "Show selection matches").harmless_for_agents())],
        },
    ];
    register_options_page(app, OptionsPage { entry: GENERAL_PAGE, contents: settings })
        .map_err(|_| CommandError::DuplicateId { id: CommandId::new(GENERAL_PAGE.id) })
}
