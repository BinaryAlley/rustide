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

/// Whether the document tabs are in several rows when one is too short for them (DOCWELL-062).
pub(crate) const TABS_IN_MULTIPLE_ROWS: Setting<bool> = Setting {
    name: "document-well.show-tabs-in-multiple-rows",
    default: false,
    description: "Whether the document tabs are shown in as many rows as they need; if not, they are in one row, and those that do not fit are only in the tab list.",
};

/// Whether the mouse wheel over the document tabs switches between one row and several (DOCWELL-062).
pub(crate) const MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS: Setting<bool> = Setting {
    name: "document-well.toggle-multiple-rows-with-mouse-wheel",
    default: true,
    description: "Whether turning the mouse wheel over the document tabs switches between one row and several.",
};

/// Whether the tab of a newly opened document goes after all others, not to the first place after the pinned ones (DOCWELL-004).
pub(crate) const INSERT_NEW_TABS_TO_THE_RIGHT: Setting<bool> = Setting {
    name: "document-well.insert-new-tabs-to-the-right",
    default: false,
    description: "Whether the tab of a newly opened document goes to the right of all others; if not, it goes to the left of all that are not pinned.",
};

/// Whether documents can open as a preview at all (DOCWELL-053).
pub(crate) const OPEN_NEW_FILES_AS_PREVIEW: Setting<bool> = Setting {
    name: "document-well.open-new-files-as-preview",
    default: true,
    description: "Whether files and comparisons that are only looked at open in the preview tab, where the next one takes their place; if not, each gets an ordinary tab.",
};

/// Whether the files that are shown while the user goes through a list of results open as a preview (DOCWELL-053).
pub(crate) const PREVIEW_FILES_IN_FIND_RESULTS: Setting<bool> = Setting {
    name: "document-well.preview-files-in-find-results",
    default: true,
    description: "Whether a file opens in the preview tab when one of its rows in a list of results is selected. It counts only while document-well.open-new-files-as-preview is on.",
};

/// Whether the windows of floating documents stay above the main window, as those of tool windows do (DOCWELL-075).
pub(crate) const FLOATING_DOCUMENTS_STAY_ON_TOP: Setting<bool> = Setting {
    name: "document-well.floating-documents-stay-on-top",
    default: false,
    description: "Whether the window of a floating document always stays above the main window, as that of a floating tool window does. It counts from the next time such a window opens.",
};

/// Whether a pinned document stays pinned when it leaves the well for a window of its own, and when it comes back (DOCWELL-075).
pub(crate) const KEEP_PINNED_WHEN_FLOATING: Setting<bool> = Setting {
    name: "document-well.keep-pinned-when-floating",
    default: false,
    description: "Whether a pinned document stays pinned when it begins to float in a window of its own, and when it gets its tab back.",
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
    SettingsRegistry::register(app, &TABS_IN_MULTIPLE_ROWS).map_err(duplicate)?;
    SettingsRegistry::register(app, &MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS).map_err(duplicate)?;
    SettingsRegistry::register(app, &INSERT_NEW_TABS_TO_THE_RIGHT).map_err(duplicate)?;
    SettingsRegistry::register(app, &OPEN_NEW_FILES_AS_PREVIEW).map_err(duplicate)?;
    SettingsRegistry::register(app, &PREVIEW_FILES_IN_FIND_RESULTS).map_err(duplicate)?;
    SettingsRegistry::register(app, &FLOATING_DOCUMENTS_STAY_ON_TOP).map_err(duplicate)?;
    SettingsRegistry::register(app, &KEEP_PINNED_WHEN_FLOATING).map_err(duplicate)
}
