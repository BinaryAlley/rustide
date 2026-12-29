//! The settings that decide about restoring packages (RESTORE-030, RESTORE-031), and their page NuGet Package Manager > General of the options window
//! (OPTNUGET-001).

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandId};
use rustide_host_protocol::RestoreChoice;
use rustide_user_interface::{
    CommandDispatcher, GroupPlace, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, RegistrationError, Setting, SettingsRegistry,
    register_options_page,
};

/// Whether packages are restored at all (RESTORE-030).
pub(crate) const DOWNLOAD_MISSING: Setting<bool> = Setting {
    name: "packages.download-missing",
    default: true,
    description: "Whether Rustide lets NuGet download packages that the open solution needs and that are not on this computer. Without this, neither opening a solution nor a build restores packages.",
};

/// Whether a build restores (RESTORE-031).
pub(crate) const RESTORE_BEFORE_BUILD: Setting<bool> = Setting {
    name: "packages.restore-before-build",
    default: true,
    description: "Whether a build restores missing packages first. Without this, it uses those that are there. It has no effect while downloading missing packages is off.",
};

/// Deletes the packages and other files that NuGet keeps on this computer. It is not built yet (OPTNUGET-001).
const CLEAR_STORAGE: CommandId = CommandId::new("packages.clear-storage");

/// The page.
const GENERAL_PAGE: OptionsEntry = OptionsEntry {
    id: "nuget-package-manager.general",
    name: "General",
    parent: Some("nuget-package-manager"),
    place: Some(GroupPlace::new(100)),
    search_words: &["package", "restore", "download", "binding redirects", "format"],
};

/// Returns what a build that starts now does about the packages.
pub(crate) fn choice_of_build(app: &App) -> RestoreChoice {
    let is_restoring = SettingsRegistry::get(app, &DOWNLOAD_MISSING) && SettingsRegistry::get(app, &RESTORE_BEFORE_BUILD);
    if is_restoring { RestoreChoice::Run } else { RestoreChoice::LeaveOut }
}

/// Registers the settings and their page.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_restore_options(app: &mut App) -> Result<(), RegistrationError> {
    for setting in [&DOWNLOAD_MISSING, &RESTORE_BEFORE_BUILD] {
        SettingsRegistry::register(app, setting).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    }
    let group = |heading: &'static str, settings: Vec<OptionsSetting>| OptionsItem::Group {
        heading: Some(OptionsHeading::Text(heading)),
        items: settings.into_iter().map(OptionsItem::Setting).collect(),
    };
    // Both decide what is downloaded, so agents may not change them (RESTORE-032).
    let restoring = vec![
        OptionsSetting::check_box(&DOWNLOAD_MISSING, "Allow NuGet to download missing packages"),
        OptionsSetting::check_box(&RESTORE_BEFORE_BUILD, "Automatically check for missing packages during build in Rustide").depends_on(&DOWNLOAD_MISSING),
    ];
    let contents = vec![
        group("Package Restore", restoring),
        group("Binding Redirects", vec![OptionsSetting::planned("Skip applying binding redirects")]),
        group(
            "Package Management",
            vec![
                OptionsSetting::planned("Default package management format:"),
                OptionsSetting::planned("Prompt for format selection on first package install"),
            ],
        ),
        OptionsItem::Button { label: "Clear All NuGet Storage", command: CLEAR_STORAGE },
    ];
    register_options_page(app, OptionsPage { entry: GENERAL_PAGE, contents })?;
    let clear = Command::new(CLEAR_STORAGE, "Clear All NuGet Storage")
        .with_agent_access(AgentAccess::UserOnly { reason: "Only the user can delete what NuGet has stored." });
    CommandDispatcher::register_placeholder(app, clear).map_err(RegistrationError::from)
}
