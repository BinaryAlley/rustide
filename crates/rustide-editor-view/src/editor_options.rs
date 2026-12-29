//! The Text Editor > General page of the options window (OPTEDITOR-001), with the settings of the editor that are shown there.

use gpui::App;
use rustide_commands::{CommandError, CommandId};
use rustide_user_interface::{
    DETECT_UTF8, GroupPlace, OptionsChoice, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, OptionsText, SettingsRegistry,
    register_options_page,
};

use crate::{
    change_tracking::CHANGE_TRACKING_MODE,
    file_health::SHOW_FILE_HEALTH_INDICATOR,
    followed_settings::{
        AUTOMATIC_DELIMITER_HIGHLIGHTING, BRACE_PAIR_COLORIZATION, CUT_OR_COPY_LINE_WITHOUT_SELECTION, DRAG_AND_DROP_TEXT_EDITING,
        FOLLOW_PROJECT_CODING_CONVENTIONS, HIGHLIGHT_CURRENT_LINE, INDICATOR_MARGIN, SELECT_SUBWORD_ON_DOUBLE_CLICK, SELECTION_MARGIN, SHOW_CARET_POSITION,
        SHOW_EDITING_CONTEXT, SHOW_ERROR_SQUIGGLES, SHOW_INDENTATION, SHOW_LINE_ENDINGS, SHOW_STRUCTURE_GUIDE_LINES, SURROUND_SELECTIONS, TRACK_CHANGES,
    },
    invisible_characters::{VIEW_BIDIRECTIONAL_CONTROL_CHARACTERS, VIEW_WHITE_SPACE, VIEW_ZERO_WIDTH_CHARACTERS},
    line_spacing::{LINE_SPACING, LINE_SPACING_NAMES},
    overwrite_mode::SHOW_TYPING_MODE,
    peek_definition::OPEN_DEFINITION_IN_PEEK_VIEW,
    selected_text::SHOW_SELECTION_MATCHES,
    selection_count::SHOW_SELECTION_COUNT,
    sticky_settings::{MAXIMUM_STICKY_LINES, PREFERENCE_CHOICES, STICKY_LINES_TO_PREFER, STICKY_SCROLL},
    symbol_navigation::{ENABLE_GO_TO_DEFINITION_ON_CLICK, GO_TO_DEFINITION_CLICK_MODIFIER},
};

/// The page of the options window.
const GENERAL_PAGE: OptionsEntry = OptionsEntry {
    id: "text-editor.general",
    name: "General",
    parent: Some("text-editor"),
    place: Some(GroupPlace::new(100)),
    search_words: &[
        "highlight",
        "selection",
        "mouse",
        "click",
        "definition",
        "peek",
        "encoding",
        "code page",
        "byte order mark",
        "sticky",
        "scroll",
        "scopes",
        "line",
        "spacing",
        "height",
        "insert",
        "overwrite",
        "bracket",
        "brace",
        "delimiter",
        "drag",
        "drop",
        "whitespace",
        "spaces",
        "tabs",
        "invisible",
        "direction",
        "error",
        "warning",
        "editorconfig",
    ],
};

/// What the list of tracking modes calls each value of the setting (EDITOR-007).
const CHANGE_TRACKING_MODE_NAMES: &[OptionsChoice] =
    &[OptionsChoice { value: "git", name: "Git changes" }, OptionsChoice { value: "file", name: "File changes" }];

/// What the list of keys calls each value of the setting (GODEF-007).
const CLICK_MODIFIER_NAMES: &[OptionsChoice] =
    &[OptionsChoice { value: "alt", name: "Alt" }, OptionsChoice { value: "ctrl", name: "Ctrl" }, OptionsChoice { value: "ctrl-alt", name: "Ctrl + Alt" }];

/// Registers the page, and the setting on it that belongs to no other part of the editor. A row whose behavior Rustide does not have yet is on it as not
/// implemented (OPTIONS-033).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_editor_options(app: &mut App) -> Result<(), CommandError> {
    SettingsRegistry::register(app, &DETECT_UTF8).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })?;
    let contents = vec![
        OptionsItem::Group { heading: Some(OptionsHeading::Text("Settings")), items: settings_rows() },
        OptionsItem::Group { heading: Some(OptionsHeading::Text("Display")), items: display_rows() },
    ];
    register_options_page(app, OptionsPage { entry: GENERAL_PAGE, contents }).map_err(|_| CommandError::DuplicateId { id: CommandId::new(GENERAL_PAGE.id) })
}

/// Returns the rows of the group "Settings", from top to bottom.
fn settings_rows() -> Vec<OptionsItem> {
    vec![
        OptionsItem::Setting(OptionsSetting::check_box(&DRAG_AND_DROP_TEXT_EDITING, "Drag and drop text editing").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&SELECT_SUBWORD_ON_DOUBLE_CLICK, "Select subword on double click").harmless_for_agents()),
        OptionsItem::Setting(
            OptionsSetting::check_box(&CUT_OR_COPY_LINE_WITHOUT_SELECTION, "Cut or Copy the current line without selection").harmless_for_agents(),
        ),
        OptionsItem::Setting(OptionsSetting::check_box(&AUTOMATIC_DELIMITER_HIGHLIGHTING, "Automatic delimiter highlighting").harmless_for_agents()),
        OptionsItem::Group {
            heading: Some(OptionsHeading::CheckBox(OptionsSetting::check_box(&TRACK_CHANGES, "Track changes").harmless_for_agents())),
            items: change_tracking_rows(),
        },
        OptionsItem::Setting(OptionsSetting::check_box(&DETECT_UTF8, "Auto-detect UTF-8 encoding without signature").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&FOLLOW_PROJECT_CODING_CONVENTIONS, "Follow project coding conventions").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::planned("Enable audio cues")),
        OptionsItem::Group {
            heading: Some(OptionsHeading::CheckBox(
                OptionsSetting::check_box(&ENABLE_GO_TO_DEFINITION_ON_CLICK, "Enable mouse click to perform Go to Definition").harmless_for_agents(),
            )),
            items: definition_click_rows(),
        },
        OptionsItem::Setting(OptionsSetting::planned("Enable image hover preview")),
        OptionsItem::Group { heading: Some(OptionsHeading::Text("Sticky scroll")), items: sticky_scroll_rows() },
    ]
}

/// Returns the rows below "Track changes".
fn change_tracking_rows() -> Vec<OptionsItem> {
    vec![OptionsItem::Setting(OptionsSetting::choice(&CHANGE_TRACKING_MODE, "Tracking mode", CHANGE_TRACKING_MODE_NAMES).harmless_for_agents())]
}

/// Returns the rows below "Enable mouse click to perform Go to Definition".
fn definition_click_rows() -> Vec<OptionsItem> {
    vec![
        OptionsItem::Setting(OptionsSetting::choice(&GO_TO_DEFINITION_CLICK_MODIFIER, "Use modifier key:", CLICK_MODIFIER_NAMES).harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&OPEN_DEFINITION_IN_PEEK_VIEW, "Open definition in peek view").harmless_for_agents()),
    ]
}

/// Returns the rows of the frame "Sticky scroll" (STICKY-030 to STICKY-032).
fn sticky_scroll_rows() -> Vec<OptionsItem> {
    vec![
        OptionsItem::Setting(
            OptionsSetting::check_box(&STICKY_SCROLL, "Group the current scopes within a scrollable region of the editor window").harmless_for_agents(),
        ),
        OptionsItem::Setting(OptionsSetting::number(&MAXIMUM_STICKY_LINES, "Maximum sticky lines:").harmless_for_agents()),
        OptionsItem::Text(OptionsText::Fixed("However many lines are allowed here, they never cover more than half of the editor.")),
        OptionsItem::Setting(
            OptionsSetting::choice(&STICKY_LINES_TO_PREFER, "When number of scopes exceeds the maximum:", &PREFERENCE_CHOICES).harmless_for_agents(),
        ),
    ]
}

/// Returns the rows of the group "Display", from top to bottom.
fn display_rows() -> Vec<OptionsItem> {
    vec![
        OptionsItem::Setting(OptionsSetting::check_box(&VIEW_WHITE_SPACE, "View whitespace").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::planned("Automatically indent when word wrap is enabled")),
        OptionsItem::Setting(
            OptionsSetting::check_box(&VIEW_BIDIRECTIONAL_CONTROL_CHARACTERS, "View bidirectional text control characters").harmless_for_agents(),
        ),
        OptionsItem::Setting(OptionsSetting::check_box(&VIEW_ZERO_WIDTH_CHARACTERS, "View zero-width characters").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&BRACE_PAIR_COLORIZATION, "Enable brace pair colorization").harmless_for_agents()),
        OptionsItem::Setting(
            OptionsSetting::check_box(&SURROUND_SELECTIONS, "Automatically surround selections when typing quotes or brackets").harmless_for_agents(),
        ),
        OptionsItem::Setting(OptionsSetting::check_box(&SELECTION_MARGIN, "Selection margin").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&INDICATOR_MARGIN, "Indicator margin").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&HIGHLIGHT_CURRENT_LINE, "Highlight current line").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&SHOW_STRUCTURE_GUIDE_LINES, "Show structure guide lines").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&SHOW_ERROR_SQUIGGLES, "Show error squiggles").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&SHOW_SELECTION_MATCHES, "Show selection matches").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&SHOW_FILE_HEALTH_INDICATOR, "Show file health indicator").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::choice(&LINE_SPACING, "Line spacing", LINE_SPACING_NAMES).harmless_for_agents()),
        OptionsItem::Group {
            heading: Some(OptionsHeading::CheckBox(
                OptionsSetting::check_box(&SHOW_EDITING_CONTEXT, "Show editing context in the editor").harmless_for_agents(),
            )),
            items: editing_context_rows(),
        },
    ]
}

/// Returns the rows below "Show editing context in the editor".
fn editing_context_rows() -> Vec<OptionsItem> {
    vec![
        OptionsItem::Setting(OptionsSetting::check_box(&SHOW_CARET_POSITION, "Line/Col").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&SHOW_SELECTION_COUNT, "Selections").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&SHOW_TYPING_MODE, "Insert/Overwrite").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&SHOW_INDENTATION, "Tab/Space").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::check_box(&SHOW_LINE_ENDINGS, "Line endings").harmless_for_agents()),
    ]
}
