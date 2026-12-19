//! The [`SettingsRegistry`] type.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use gpui::{App, AppContext as _, Entity, Global};
use rustide_workspace::SettingsFile;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{ClosedFolder, ClosedFolders, ExitWork, Setting, register_exit_work, settings_store::SettingsStore};

/// What an agent is told that tries to use the folder of the settings file (MCPOPTIONS-054).
const SETTINGS_FOLDER_REFUSAL: &str = "This did not run. AI agents cannot change Rustide's own settings files.";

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
/// When the file cannot be read or written, everything above still holds, only that the choices end with Rustide. The log says why.
#[derive(Debug)]
pub struct SettingsRegistry {
    /// The settings and their values. Changing them there tells nobody, which is why they are not here.
    store: Entity<SettingsStore>,
}

impl Global for SettingsRegistry {}

impl SettingsRegistry {
    /// Reads the settings file in `folder` in the background, and from then on writes what the user changes to it. Without a folder the settings are kept in
    /// memory only, as they are when this is never called. The application calls it once. The folder is closed to AI agents from then on (MCPOPTIONS-054).
    pub fn start(app: &mut App, folder: Option<PathBuf>) {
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
    /// Returns the name when a setting with it is already registered.
    pub fn register<T>(app: &mut App, setting: &Setting<T>) -> Result<(), &'static str>
    where
        T: Clone + PartialEq + DeserializeOwned + 'static,
    {
        let default = setting.default.clone();
        let differs_from_default = move |value: &Value| T::deserialize(value).map(|chosen| chosen != default).map_err(|error| error.to_string());
        Self::store(app).update(app, |settings, _| settings.register(setting.name, setting.description, Box::new(differs_from_default)))
    }

    /// Returns the name and description of every registered setting, sorted by name.
    pub fn settings(app: &App) -> Vec<(&'static str, &'static str)> {
        app.try_global::<Self>().map_or_else(Vec::new, |registry| registry.store.read(app).settings())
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
    /// that a later version with another default does not change the choice.
    pub fn set<T>(app: &mut App, setting: &Setting<T>, value: T)
    where
        T: Clone + PartialEq + Serialize + DeserializeOwned,
    {
        let is_change = Self::get(app, setting) != value;
        match serde_json::to_value(value) {
            Ok(chosen) => Self::store(app).update(app, |settings, context| settings.choose(setting.name, chosen, is_change, context)),
            Err(error) => tracing::error!(%error, name = setting.name, "a setting has a value that cannot be kept"),
        }
    }

    /// Tells everyone who observes the settings in `store` that a value changed.
    pub(crate) fn notify(store: Entity<SettingsStore>, app: &mut App) {
        app.set_global(Self { store });
    }

    /// Returns the settings of `app`, which has none until they are needed.
    fn store(app: &mut App) -> Entity<SettingsStore> {
        if let Some(registry) = app.try_global::<Self>() {
            return registry.store.clone();
        }
        let store = app.new(SettingsStore::new);
        app.set_global(Self { store: store.clone() });
        store
    }
}

/// Closes the settings' folder `folder` to agents: by its name at once, and where that leads as soon as the disk has told.
fn close_to_agents(app: &mut App, folder: &Path) {
    let named_folder = ClosedFolder::new(folder, SETTINGS_FOLDER_REFUSAL);
    ClosedFolders::close(app, named_folder.clone());
    let following = app.background_spawn(async move { named_folder.follow() });
    app.spawn(async move |task_app| {
        let followed_folder = following.await;
        task_app.update(|close_app| ClosedFolders::close(close_app, followed_folder));
    })
    .detach();
}
