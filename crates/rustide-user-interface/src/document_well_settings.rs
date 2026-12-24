//! The settings of the document well.

use gpui::App;
use rustide_commands::{CommandError, CommandId};

use crate::{Setting, SettingsRegistry, color_tabs_by::ColorTabsBy, tab_width::TabWidth};

/// How narrow a document tab may be (DOCWELL-008).
pub(crate) const MINIMUM_TAB_WIDTH: Setting<TabWidth> = Setting {
    name: "document-well.minimum-tab-width",
    default: TabWidth::DEFAULT_MINIMUM,
    description: "How narrow a document tab may be, the gap after it included, in logical pixels: a whole number from 40 to 500.",
};

/// How wide a document tab may be (DOCWELL-008).
pub(crate) const MAXIMUM_TAB_WIDTH: Setting<TabWidth> = Setting {
    name: "document-well.maximum-tab-width",
    default: TabWidth::DEFAULT_MAXIMUM,
    description: "How wide a document tab may be, the gap after it included, in logical pixels: a whole number from 40 to 500. It counts for both limits when the minimum is above it.",
};

/// What decides the colors of the document tabs (DOCWELL-013).
pub(crate) const COLOR_TABS_BY: Setting<ColorTabsBy> = Setting {
    name: "document-well.color-tabs-by",
    default: ColorTabsBy::FileExtension,
    description: "What decides the color of a document tab: file-extension, project, or none for tabs without colors.",
};

/// Whether the pinned tabs stand in a row of their own above the others (DOCWELL-027).
pub(crate) const PINNED_TABS_HAVE_THEIR_OWN_ROW: Setting<bool> = Setting {
    name: "document-well.pinned-tabs-have-their-own-row",
    default: false,
    description: "Whether the pinned document tabs stand in a row of their own, above the other tabs.",
};

/// Whether the tab of a newly opened document goes after all others, not to the first place after the pinned ones (DOCWELL-004).
pub(crate) const INSERT_NEW_TABS_TO_THE_RIGHT: Setting<bool> = Setting {
    name: "document-well.insert-new-tabs-to-the-right",
    default: false,
    description: "Whether the tab of a newly opened document goes to the right of all others; if not, it goes to the left of all that are not pinned.",
};

/// Registers the settings of the document well.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_document_well_settings(app: &mut App) -> Result<(), CommandError> {
    let duplicate = |name| CommandError::DuplicateId { id: CommandId::new(name) };
    SettingsRegistry::register(app, &MINIMUM_TAB_WIDTH).map_err(duplicate)?;
    SettingsRegistry::register(app, &MAXIMUM_TAB_WIDTH).map_err(duplicate)?;
    SettingsRegistry::register(app, &COLOR_TABS_BY).map_err(duplicate)?;
    SettingsRegistry::register(app, &PINNED_TABS_HAVE_THEIR_OWN_ROW).map_err(duplicate)?;
    SettingsRegistry::register(app, &INSERT_NEW_TABS_TO_THE_RIGHT).map_err(duplicate)
}
