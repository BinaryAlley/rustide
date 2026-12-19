//! Choosing settings as the user does, and starting them with a settings file, for the tests of the features that follow a setting (ADR 0004). The settings are
//! named as they are in the file, so these tests hold whatever the features call them.

use std::{fs, io};

use gpui::TestAppContext;
use rustide_user_interface::{Setting, SettingsRegistry};
use serde_json::Value;
use tempfile::TempDir;

/// Gives the setting `name` the value `value`, as the user chose it, and lets everything happen that follows from it.
pub(crate) fn choose(context: &TestAppContext, name: &'static str, value: Value) {
    let setting = Setting { name, default: Value::Null, description: "" };
    context.update(|app| SettingsRegistry::set(app, &setting, value));
    context.run_until_parked();
}

/// Starts the settings with a file that holds `values`, and lets it be read. Returns the folder of the file, which is removed when it is dropped.
///
/// # Errors
///
/// Returns why the file could not be written.
pub(crate) fn start_with_file(context: &TestAppContext, values: &Value) -> io::Result<TempDir> {
    let folder = tempfile::tempdir()?;
    fs::write(folder.path().join("settings.json"), values.to_string())?;
    context.update(|app| SettingsRegistry::start(app, Some(folder.path().to_path_buf())));
    context.run_until_parked();
    Ok(folder)
}

/// Returns those of `names` that no registered setting has, or whose setting has no description.
pub(crate) fn not_registered(context: &TestAppContext, names: &[&'static str]) -> Vec<&'static str> {
    let registered = context.read(SettingsRegistry::settings);
    let is_registered = |name: &&str| registered.iter().any(|(registered_name, description)| registered_name == name && !description.is_empty());
    names.iter().copied().filter(|name| !is_registered(name)).collect()
}
