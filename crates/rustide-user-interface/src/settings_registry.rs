//! The [`SettingsRegistry`] type.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use gpui::{App, AppContext as _, Entity, Global, Task};
use rustide_workspace::SettingsFile;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{
    ClosedFolder, ClosedFolders, ExitWork, Setting,
    agent_permissions::{AgentPermissions, MCP_ENABLED},
    allowed_values::AllowedValues,
    any_setting::AnySetting,
    register_exit_work,
    settings_store::SettingsStore,
};

/// What an agent is told that tries to use the folder of the settings file (MCPOPTIONS-054) or one named `.rt` (SOLSTATE-006).
pub(crate) const SETTINGS_FOLDER_REFUSAL: &str = "This did not run. AI agents cannot change Rustide's own settings files.";

/// How the names of the settings begin that decide what AI agents may do. No feature can register or change one (MCPOPTIONS-051).
const AGENT_SETTINGS_PREFIX: &str = "mcp.";

/// How long Rustide waits for the settings file when it exits (EXITING-011).
const WRITING_PATIENCE: Duration = Duration::from_secs(10);

/// The user's settings: what features ask the user to choose and Rustide keeps from one run to the next (ADR 0004).
///
/// This is the settings extension point. Its contract:
///
/// - A feature declares each choice as a [`Setting`] and registers it once with [`SettingsRegistry::register`], when it is created. It may do so before or
///   after the application started the settings, and before or after the settings file was read.
/// - [`SettingsRegistry::get`] answers from memory, so it may be called while something is drawn. Until the file was read, while the user has chosen nothing,
///   and when the file has a value of another type, the answer is the default.
/// - [`SettingsRegistry::set`] changes the value at once. The file is written soon after, in the background, and at the latest when Rustide exits.
/// - Whoever shows a value or depends on it follows it with gpui's `observe_global::<SettingsRegistry>`. The observers are told when a value changed, whether
///   the user changed it or the file was read; they are not told which one, so they compare it with the one they know.
///
/// - A setting whose name begins with `mcp.` decides what AI agents may do. Registering one is refused, and changing one does nothing (MCPOPTIONS-051).
/// - The user changes a setting in the options window once a feature puts it on a page ([`crate::register_options_page`]). Agents read every registered setting
///   as the state `options.settings`.
///
/// When the file cannot be read or written, everything above still holds, only that the choices end with Rustide. The log says why, and the status bar says
/// when a choice could not be written.
#[derive(Debug)]
pub struct SettingsRegistry {
    /// The settings and their values. Changing them there tells nobody, which is why they are not here.
    store: Entity<SettingsStore>,
}

impl Global for SettingsRegistry {}

/// Rustide's own folder in the user's configuration folder, where features keep what they remember between runs (ADR 0004). It is set when the settings start
/// and stays absent when they are kept in memory only.
struct UserConfigurationFolder(Option<PathBuf>);

impl Global for UserConfigurationFolder {}

/// Returns the folder that holds Rustide's own files in the user's configuration folder, when there is one (BUILDCONFIG-022).
pub fn configuration_folder(app: &App) -> Option<PathBuf> {
    app.try_global::<UserConfigurationFolder>().and_then(|folder| folder.0.clone())
}

impl SettingsRegistry {
    /// Reads the settings file in `folder` in the background, and from then on writes what the user changes to it. Without a folder the settings are kept in
    /// memory only, as they are when this is never called. The application calls it once. The folder is closed to AI agents from then on (MCPOPTIONS-054).
    pub fn start(app: &mut App, folder: Option<PathBuf>) {
        app.set_global(UserConfigurationFolder(folder.clone()));
        let store = Self::store(app);
        if let Some(folder) = folder {
            close_to_agents(app, &folder);
            store.update(app, |settings, context| settings.follow_file(SettingsFile::new(folder), context));
            let finish = Rc::new(move |finish_app: &mut App| store.read(finish_app).finish_writing(finish_app.background_executor()));
            if let Err(error) = register_exit_work(app, ExitWork { name: "Settings", limit: WRITING_PATIENCE, finish }) {
                tracing::error!(%error, "Rustide does not wait for the settings when it exits");
            }
        } else {
            tracing::warn!("no folder for the user's configuration is known, so settings are not kept");
        }
    }

    /// Registers `setting`.
    ///
    /// # Errors
    ///
    /// Returns the name when a setting with it is already registered, or when it begins with `mcp.`.
    pub fn register<T>(app: &mut App, setting: &Setting<T>) -> Result<(), &'static str>
    where
        T: Clone + PartialEq + Serialize + DeserializeOwned + 'static,
    {
        if Self::decides_about_agents(setting.name) {
            return Err(setting.name);
        }
        Self::register_any(app, setting)
    }

    /// Registers `setting`, which decides what AI agents may do. Only Rustide itself has such settings ([`AgentPermissions`]).
    ///
    /// # Errors
    ///
    /// Returns the name when a setting with it is already registered.
    pub(crate) fn register_for_agents(app: &mut App, setting: &Setting<bool>) -> Result<(), &'static str> {
        Self::register_any(app, setting)
    }

    /// Returns the name and description of every registered setting, sorted by name.
    pub fn settings(app: &App) -> Vec<(&'static str, &'static str)> {
        app.try_global::<Self>()
            .map_or_else(Vec::new, |registry| registry.store.read(app).settings().map(|setting| (setting.name(), setting.description())).collect())
    }

    /// Returns a task that ends once the settings file was read, for what must not go by a default that the user has changed. It ends at once when the settings
    /// have no file.
    pub fn loaded(app: &mut App) -> Task<()> {
        let Some(loaded) = Self::store(app).update(app, |settings, _| settings.wait_for_file()) else { return Task::ready(()) };
        app.background_spawn(async move {
            if loaded.await.is_err() {
                tracing::debug!("the settings were gone before their file was read");
            }
        })
    }

    /// Returns the value of `setting`: what the user chose, or else its default.
    pub fn get<T>(app: &App, setting: &Setting<T>) -> T
    where
        T: Clone + DeserializeOwned,
    {
        let chosen = app.try_global::<Self>().and_then(|registry| registry.store.read(app).value(setting.name));
        chosen.and_then(|value| T::deserialize(value).ok()).unwrap_or_else(|| setting.default.clone())
    }

    /// Gives `setting` the value `value`, as the user chose it, and tells the observers when that changes it. A value equal to the default is kept as well, so
    /// that a later version with another default does not change the choice. A setting whose name begins with `mcp.` stays as it is.
    pub fn set<T>(app: &mut App, setting: &Setting<T>, value: T)
    where
        T: Clone + PartialEq + Serialize + DeserializeOwned,
    {
        if Self::decides_about_agents(setting.name) {
            tracing::error!(name = setting.name, "a feature may not change what AI agents may do");
            return;
        }
        let is_change = Self::get(app, setting) != value;
        match serde_json::to_value(value) {
            Ok(chosen) => {
                let choices = Map::from_iter([(setting.name.to_owned(), chosen)]);
                Self::store(app).update(app, |settings, context| settings.choose(choices, is_change, context));
            }
            Err(error) => tracing::error!(%error, name = setting.name, "a setting has a value that cannot be kept"),
        }
    }

    /// Returns whether the setting `name` decides what AI agents may do.
    pub(crate) fn decides_about_agents(name: &str) -> bool {
        name.starts_with(AGENT_SETTINGS_PREFIX)
    }

    /// Returns whether a setting named `name` is registered.
    pub(crate) fn is_registered(app: &App, name: &str) -> bool {
        Self::value_in_force(app, name).is_some()
    }

    /// Returns what the registered setting `name` allows.
    pub(crate) fn allowed(app: &App, name: &str) -> Option<AllowedValues> {
        app.try_global::<Self>()?.store.read(app).settings().find(|setting| setting.name() == name).map(AnySetting::allowed)
    }

    /// Returns whether the settings file was not read yet, so that only the defaults are known.
    pub(crate) fn is_loading(app: &App) -> bool {
        app.try_global::<Self>().is_some_and(|registry| registry.store.read(app).is_loading())
    }

    /// Returns what the user chose for `name`, as it stands in the settings file, whether it is in force or not.
    pub(crate) fn chosen_value(app: &App, name: &str) -> Option<Value> {
        app.try_global::<Self>().and_then(|registry| registry.store.read(app).value(name).cloned())
    }

    /// Switches everything off for AI agents that is not on in the settings file any more, because another Rustide or the user switched it off there. The
    /// returned task ends when that is done (MCPOPTIONS-044).
    pub(crate) fn follow_file_for_agents(app: &mut App) -> Task<()> {
        Self::store(app).update(app, |settings, context| settings.switch_off_as_in_file(Self::decides_about_agents, context))
    }

    /// Does what [`Self::follow_file_for_agents`] does whenever the settings file changes, as long as `is_needed`.
    pub(crate) fn watch_file_for_agents(app: &mut App, is_needed: bool) {
        Self::store(app).update(app, |settings, context| settings.follow_switching_off(is_needed, Self::decides_about_agents, context));
    }

    /// Returns the value of the registered setting `name` that is in force, as the settings file has it. A permission is off while MCP is (MCPOPTIONS-015).
    pub(crate) fn value_in_force(app: &App, name: &str) -> Option<Value> {
        let value = app.try_global::<Self>()?.store.read(app).value_in_force(name)?;
        let is_kept_off = Self::decides_about_agents(name) && name != MCP_ENABLED.name && !AgentPermissions::is_mcp_on(app);
        Some(if is_kept_off { Value::Bool(false) } else { value })
    }

    /// Returns what `describe` returns for every registered setting, sorted by name.
    pub(crate) fn describe<T>(app: &App, describe: impl FnMut(&dyn AnySetting) -> T) -> Vec<T> {
        app.try_global::<Self>().map_or_else(Vec::new, |registry| registry.store.read(app).settings().map(describe).collect())
    }

    /// Takes the values in `choices` as the user's, all together: whoever observes the settings never sees one without the others (OPTIONS-050). Each is a
    /// value of the registered setting it is named after.
    pub(crate) fn set_together(app: &mut App, choices: BTreeMap<&'static str, Value>) {
        let is_change = choices.iter().any(|(name, value)| Self::value_in_force(app, name).as_ref() != Some(value));
        let choices = choices.into_iter().map(|(name, value)| (name.to_owned(), value)).collect();
        Self::store(app).update(app, |settings, context| settings.choose(choices, is_change, context));
    }

    /// Registers `setting` whatever its name is.
    fn register_any<T>(app: &mut App, setting: &Setting<T>) -> Result<(), &'static str>
    where
        T: Clone + PartialEq + Serialize + DeserializeOwned + 'static,
    {
        let registered: Box<dyn AnySetting> = Box::new(setting.clone());
        Self::store(app).update(app, |settings, _| settings.register(registered))
    }

    /// Tells everyone who observes the settings in `store` that a value changed.
    pub(crate) fn notify(store: Entity<SettingsStore>, app: &mut App) {
        app.set_global(Self { store });
    }

    /// Returns the settings of `app`, which has none until they are needed.
    pub(crate) fn store(app: &mut App) -> Entity<SettingsStore> {
        if let Some(registry) = app.try_global::<Self>() {
            return registry.store.clone();
        }
        let store = app.new(SettingsStore::new);
        app.set_global(Self { store: store.clone() });
        store
    }
}

/// Closes `folder`, in which Rustide keeps something for itself, to agents: by its name at once, and where that leads as soon as the disk has told.
pub(crate) fn close_to_agents(app: &mut App, folder: &Path) {
    let named_folder = ClosedFolder::new(folder, SETTINGS_FOLDER_REFUSAL);
    ClosedFolders::close(app, named_folder.clone());
    let following = app.background_spawn(async move { named_folder.follow() });
    app.spawn(async move |task_app| {
        let followed_folder = following.await;
        task_app.update(|close_app| ClosedFolders::close(close_app, followed_folder));
    })
    .detach();
}
