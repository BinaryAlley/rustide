//! The Text Editor > Advanced page of the options window (OPTEDITOR-002), with the settings of the editor and of comparisons that are shown there.

use gpui::App;
use rustide_commands::{CommandError, CommandId};
use rustide_platform::can_add_html_to_clipboard;
use rustide_user_interface::{GroupPlace, OptionsChoice, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, register_options_page};

use crate::{
    change_mark_press::OPEN_FROM_MARGIN,
    comparison_modes::DISPLAY_MODE,
    comparison_overview::SHOW_OVERVIEW_MARGIN,
    completion_settings::DEFAULT_COMPLETION_MODE,
    followed_settings::{ADAPTIVE_FORMATTING, BOX_SELECTION},
    horizontal_scroll_bar::HORIZONTAL_SCROLL_BAR_LOCATION,
    rich_copy::{COPY_RICH_TEXT, RICH_TEXT_MAXIMUM_LENGTH},
    scrolling_sensitivity::{HORIZONTAL_SCROLLING_SENSITIVITY, VERTICAL_SCROLLING_SENSITIVITY},
};

/// The page of the options window.
const ADVANCED_PAGE: OptionsEntry = OptionsEntry {
    id: "text-editor.advanced",
    name: "Advanced",
    parent: Some("text-editor"),
    place: Some(GroupPlace::new(200)),
    search_words: &[
        "difference",
        "comparison",
        "compare",
        "overview",
        "margin",
        "completion",
        "suggestions",
        "box",
        "column",
        "carets",
        "tabs",
        "spaces",
        "indentation",
        "copy",
        "cut",
        "clipboard",
        "color",
        "scroll",
        "mouse",
        "wheel",
        "touchpad",
    ],
};

/// What the list of ways to mark a difference calls each value of the setting (COMPARE-091).
const DISPLAY_MODE_NAMES: &[OptionsChoice] = &[
    OptionsChoice { value: "wholeLine", name: "Whole line" },
    OptionsChoice { value: "codeContour", name: "Code contour" },
    OptionsChoice { value: "blockOutline", name: "Block outline" },
    OptionsChoice { value: "mixedOutline", name: "Mixed outline" },
];

/// What the list of clicks in the margin calls each value of the setting (COMPARE-094).
const OPEN_FROM_MARGIN_NAMES: &[OptionsChoice] = &[
    OptionsChoice { value: "singleClick", name: "Single click" },
    OptionsChoice { value: "doubleClick", name: "Double click" },
    OptionsChoice { value: "off", name: "Off" },
];

/// What the list of completion modes calls each value of the setting (COMPLETION-080).
const DEFAULT_COMPLETION_MODE_NAMES: &[OptionsChoice] = &[
    OptionsChoice { value: "automatic", name: "Automatic" },
    OptionsChoice { value: "tab-only", name: "Tab-only" },
    OptionsChoice { value: "last-used", name: "Last used" },
];

/// What the list of places of the horizontal scroll bar calls each value of the setting (EDITOR-039).
const SCROLL_BAR_LOCATION_NAMES: &[OptionsChoice] = &[
    OptionsChoice { value: "adjust", name: "Adjust according to available space" },
    OptionsChoice { value: "in-bottom-bar", name: "Always show in the bottom bar" },
    OptionsChoice { value: "above-bottom-bar", name: "Always show above the bottom bar" },
];

/// Registers the page. A row whose behavior Rustide does not have yet is on it as not implemented (OPTIONS-033).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_editor_advanced_options(app: &mut App) -> Result<(), CommandError> {
    register_options_page(app, OptionsPage { entry: ADVANCED_PAGE, contents: rows() })
        .map_err(|_| CommandError::DuplicateId { id: CommandId::new(ADVANCED_PAGE.id) })
}

/// Returns the rows of the page, from top to bottom.
fn rows() -> Vec<OptionsItem> {
    vec![
        OptionsItem::Setting(OptionsSetting::choice(&DISPLAY_MODE, "Difference display mode:", DISPLAY_MODE_NAMES).harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&SHOW_OVERVIEW_MARGIN, "Show the difference overview margin").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::choice(&OPEN_FROM_MARGIN, "Click to peek in margin:", OPEN_FROM_MARGIN_NAMES).harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::planned("Word based suggestions in files without language support")),
        OptionsItem::Setting(OptionsSetting::choice(&DEFAULT_COMPLETION_MODE, "Default completion mode:", DEFAULT_COMPLETION_MODE_NAMES).harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::planned("Allow reference hints to displace the caret line")),
        OptionsItem::Setting(OptionsSetting::planned("Show file level reference hints")),
        OptionsItem::Setting(OptionsSetting::check_box(&BOX_SELECTION, "Use box selection").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&ADAPTIVE_FORMATTING, "Use adaptive formatting").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::planned("Use indexing with Find in Files")),
        rich_text_group(),
        OptionsItem::Group { heading: Some(OptionsHeading::Text("Touchpad and mouse wheel scrolling sensitivity")), items: scrolling_rows() },
        OptionsItem::Setting(
            OptionsSetting::choice(&HORIZONTAL_SCROLL_BAR_LOCATION, "Editor horizontal scrollbar location:", SCROLL_BAR_LOCATION_NAMES).harmless_for_agents(),
        ),
        OptionsItem::Setting(OptionsSetting::planned_choice("Text rendering method")),
    ]
}

/// Returns the frame "Copy rich text on copy/cut", which is not implemented where the system has no way for it (EDITOR-145).
fn rich_text_group() -> OptionsItem {
    const LABEL: &str = "Copy rich text on copy/cut";
    const LENGTH_LABEL: &str = "Max length:";
    let (heading, length) = if can_add_html_to_clipboard() {
        (
            OptionsSetting::check_box(&COPY_RICH_TEXT, LABEL).harmless_for_agents(),
            OptionsSetting::number(&RICH_TEXT_MAXIMUM_LENGTH, LENGTH_LABEL).harmless_for_agents(),
        )
    } else {
        (OptionsSetting::planned(LABEL), OptionsSetting::planned_number(LENGTH_LABEL))
    };
    OptionsItem::Group { heading: Some(OptionsHeading::CheckBox(heading)), items: vec![OptionsItem::Setting(length)] }
}

/// Returns the rows of the frame "Touchpad and mouse wheel scrolling sensitivity".
fn scrolling_rows() -> Vec<OptionsItem> {
    vec![
        OptionsItem::Setting(
            OptionsSetting::number(&VERTICAL_SCROLLING_SENSITIVITY, "Vertical scrolling sensitivity (lines per scroll):").harmless_for_agents(),
        ),
        OptionsItem::Setting(
            OptionsSetting::number(&HORIZONTAL_SCROLLING_SENSITIVITY, "Horizontal scrolling sensitivity (characters per scroll):").harmless_for_agents(),
        ),
    ]
}
