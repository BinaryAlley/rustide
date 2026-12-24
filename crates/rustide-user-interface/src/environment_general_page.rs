//! The page Environment > General of the options window (specs/options/pages/environment.md, OPTENV-017 to OPTENV-023).

use std::iter::once;

use gpui::App;

use crate::{
    GroupPlace, OptionsChoice, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, RegistrationError,
    docking_commands::CLOSE_BUTTON_AFFECTS_ACTIVE_TOOL_WINDOW_ONLY,
    environment_settings::{TITLE_CASE_MENU_BAR, TOOLTIP_COLORS, WINDOW_MENU_ITEM_COUNT},
    recent_solutions::ITEM_COUNT,
    register_options_page,
};

/// What the list of tooltip colors calls each value of the setting (OPTENV-023).
const TOOLTIP_COLOR_NAMES: &[OptionsChoice] = &[OptionsChoice { value: "light", name: "Light" }, OptionsChoice { value: "dark", name: "Dark" }];

/// Registers the page with the settings of the shell that are about how Rustide looks and what its windows do, after [`crate::register_shell_commands`] and
/// [`crate::register_docking_commands`] have registered those. A row whose behavior Rustide does not have yet is on the page as not implemented
/// (OPTENV-019).
///
/// # Errors
///
/// Returns the error of [`register_options_page`].
pub fn register_environment_general_page(app: &mut App) -> Result<(), RegistrationError> {
    let entry = OptionsEntry {
        id: "environment.general",
        name: "General",
        parent: Some("environment"),
        place: Some(GroupPlace::new(100)),
        search_words: &["Color Theme", "Tooltip", "Menu bar", "Recent", "Status bar", "Close button", "Auto Hide", "Startup"],
    };
    let visual_experience = [
        OptionsSetting::planned_choice("Color Theme:"),
        OptionsSetting::choice(&TOOLTIP_COLORS, "Tooltip colors:", TOOLTIP_COLOR_NAMES).harmless_for_agents(),
        OptionsSetting::planned("Separate font settings from color theme selection"),
        OptionsSetting::planned("Use the system's high contrast settings").requires_restart(),
        OptionsSetting::check_box(&TITLE_CASE_MENU_BAR, "Apply title case styling to menu bar").harmless_for_agents(),
        OptionsSetting::planned("Use compact menu and search bar").requires_restart(),
        OptionsSetting::planned("Optimize rendering for screens with different pixel densities").requires_restart(),
        OptionsSetting::planned("Automatically adjust visual experience based on client performance"),
        OptionsSetting::planned("Enable rich client visual experience").indented(),
        OptionsSetting::planned("Use hardware graphics acceleration if available").indented(),
    ];
    let below_the_group = [
        OptionsSetting::number(&WINDOW_MENU_ITEM_COUNT, "Items to show in Window menu:").harmless_for_agents(),
        OptionsSetting::number(&ITEM_COUNT, "Items to show in recently used files list:").harmless_for_agents(),
        OptionsSetting::planned("Show status bar").requires_restart(),
        OptionsSetting::check_box(&CLOSE_BUTTON_AFFECTS_ACTIVE_TOOL_WINDOW_ONLY, "Close button affects active tool window only").harmless_for_agents(),
        OptionsSetting::planned("Auto Hide button affects active tool window only"),
        OptionsSetting::planned_choice("On startup, open:"),
    ];
    let group = OptionsItem::Group { heading: Some(OptionsHeading::Text("Visual Experience")), items: visual_experience.map(OptionsItem::Setting).to_vec() };
    let contents = once(group).chain(below_the_group.map(OptionsItem::Setting)).collect();
    register_options_page(app, OptionsPage { entry, contents })
}
