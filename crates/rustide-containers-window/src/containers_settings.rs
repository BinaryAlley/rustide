//! The settings of the Containers window and their page of the options window (CONTAINERS-090).

use gpui::App;
use rustide_user_interface::{
    GroupPlace, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, RegistrationError, Setting, SettingsRegistry, register_options_page,
};

use crate::detail_columns::COLUMNS_SETTING;

/// Whether Prune of containers asks first (CONTAINERS-065).
pub(crate) const CONFIRM_PRUNING_CONTAINERS: Setting<bool> = Setting {
    name: "containers.confirm-before-pruning-containers",
    default: true,
    description: "Whether the Containers window asks before it removes every stopped container.",
};

/// Whether Prune of images asks first (CONTAINERS-066).
pub(crate) const CONFIRM_PRUNING_IMAGES: Setting<bool> = Setting {
    name: "containers.confirm-before-pruning-images",
    default: true,
    description: "Whether the Containers window asks before it removes every image without a name that no container uses.",
};

/// Whether Remove of a container asks first (CONTAINERS-063).
pub(crate) const CONFIRM_REMOVING_CONTAINER: Setting<bool> = Setting {
    name: "containers.confirm-before-removing-a-container",
    default: true,
    description: "Whether the Containers window asks before it removes a container.",
};

/// Whether Remove of an image asks first (CONTAINERS-064).
pub(crate) const CONFIRM_REMOVING_IMAGE: Setting<bool> = Setting {
    name: "containers.confirm-before-removing-an-image",
    default: true,
    description: "Whether the Containers window asks before it removes an image.",
};

/// How the row of a container is named (CONTAINERS-091).
pub(crate) const DISPLAY_STRING_FORMAT: Setting<String> = Setting {
    name: "containers.display-string-format",
    default: String::new(),
    description: "How the Containers window names a container. The text can hold {ContainerName}, {ImageName}, {ContainerID} and {ProjectName}; while it is empty, a container is named by its image and its name.",
};

/// Whether the containers of a Compose project stand in a group of their own (CONTAINERS-021).
pub(crate) const GROUP_BY_COMPOSE_PROJECT: Setting<bool> = Setting {
    name: "containers.group-by-compose-project",
    default: true,
    description: "Whether the Containers window shows the containers of each Compose project in a group of their own.",
};

/// Registers the settings of the window and their page Container Tools > Containers Window. How the columns are arranged is on no page: the user changes it in
/// the tables themselves (CONTAINERS-046).
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateSetting`] when a setting is registered already, and the error of [`register_options_page`].
pub(crate) fn register_containers_settings(app: &mut App) -> Result<(), RegistrationError> {
    let duplicate = |name| RegistrationError::DuplicateSetting { name };
    for setting in [&CONFIRM_PRUNING_CONTAINERS, &CONFIRM_PRUNING_IMAGES, &CONFIRM_REMOVING_CONTAINER, &CONFIRM_REMOVING_IMAGE, &GROUP_BY_COMPOSE_PROJECT] {
        SettingsRegistry::register(app, setting).map_err(duplicate)?;
    }
    SettingsRegistry::register(app, &DISPLAY_STRING_FORMAT).map_err(duplicate)?;
    SettingsRegistry::register(app, &COLUMNS_SETTING).map_err(duplicate)?;
    let entry = OptionsEntry {
        id: "container-tools.containers-window",
        name: "Containers Window",
        parent: Some("container-tools"),
        place: Some(GroupPlace::new(300)),
        search_words: &["Containers", "Images", "Prune", "Remove", "Compose", "Display string format"],
    };
    // The four questions protect the user, so only the user switches them off (OPTIONS-081). The options window has no text box yet, so the display format
    // is changed in the settings file until it has one (CONTAINERS-091).
    let settings = [
        OptionsSetting::check_box(&CONFIRM_PRUNING_CONTAINERS, "Confirm before pruning containers"),
        OptionsSetting::check_box(&CONFIRM_PRUNING_IMAGES, "Confirm before pruning images"),
        OptionsSetting::check_box(&CONFIRM_REMOVING_CONTAINER, "Confirm before removing a container"),
        OptionsSetting::check_box(&CONFIRM_REMOVING_IMAGE, "Confirm before removing an image"),
        OptionsSetting::planned("Confirm before running large number of images"),
        OptionsSetting::planned("Display string format to use in the Containers window"),
        OptionsSetting::check_box(&GROUP_BY_COMPOSE_PROJECT, "Group containers by the Compose project").harmless_for_agents(),
    ];
    let group = OptionsItem::Group { heading: Some(OptionsHeading::Text("General")), items: settings.map(OptionsItem::Setting).to_vec() };
    register_options_page(app, OptionsPage { entry, contents: vec![group] })
}
