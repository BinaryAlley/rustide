//! Unit tests for [`SettingsStore`](crate::settings_store::SettingsStore), through [`SettingsRegistry`], which alone uses it (ADR 0004).

use std::{cell::Cell, collections::HashMap, fs, path::Path, rc::Rc, time::Duration};

use gpui::{TestAppContext, TestDispatcher};
use serde_json::{Value, json};

use crate::{Setting, SettingsRegistry, settings_store::WRITE_DELAY};

/// A setting that is a whole number that is not negative.
const SIZE: Setting<u32> = Setting { name: "editor.size", default: 10, description: "The size." };

/// Another one.
const WIDTH: Setting<u32> = Setting { name: "editor.width", default: 80, description: "The width." };

/// Starts the settings with the file in `folder`, registers [`SIZE`] and [`WIDTH`], and lets the file be read.
fn start(folder: &Path) -> TestAppContext {
    let context = TestAppContext::build(TestDispatcher::new(0), None);
    let registered = context.update(|app| {
        SettingsRegistry::start(app, Some(folder.to_path_buf()));
        SettingsRegistry::register(app, &SIZE)?;
        SettingsRegistry::register(app, &WIDTH)
    });
    context.run_until_parked();
    assert_eq!(registered, Ok(()));
    context
}

/// Gives `setting` the value `value`, and enough time to be written.
fn choose(context: &TestAppContext, setting: &Setting<u32>, value: u32) {
    context.update(|app| SettingsRegistry::set(app, setting, value));
    context.executor().advance_clock(WRITE_DELAY * 2);
    context.run_until_parked();
}

/// Returns what the settings file in `folder` holds, or null when it cannot be read.
fn file_in(folder: &Path) -> Value {
    fs::read(folder.join("settings.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

#[test]
fn set_when_an_earlier_write_failed_should_write_both_changes() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let in_the_way = folder.path().join("settings.json");
    fs::create_dir_all(&in_the_way).expect("the folder can be created");
    let context = start(folder.path());
    choose(&context, &SIZE, 20);
    fs::remove_dir(&in_the_way).expect("the folder is empty");
    context.executor().advance_clock(Duration::from_secs(60));

    // Act
    let before = file_in(folder.path());
    choose(&context, &WIDTH, 100);

    // Assert
    assert_eq!(before, Value::Null, "it is not tried again and again");
    assert_eq!(file_in(folder.path()), json!({ "editor.size": 20, "editor.width": 100 }));
}

#[test]
fn set_when_its_write_failed_should_be_written_when_rustide_exits() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let in_the_way = folder.path().join("settings.json");
    fs::create_dir_all(&in_the_way).expect("the folder can be created");
    let context = start(folder.path());
    choose(&context, &SIZE, 20);
    fs::remove_dir(&in_the_way).expect("the folder is empty");
    context.executor().set_block_on_ticks(10_000..=10_000);

    // Act
    context.quit();

    // Assert
    assert_eq!(file_in(folder.path()), json!({ "editor.size": 20 }));
}

/// The user's choice replaces a value of the wrong type in the file, even when it is the default, which the setting had all along.
#[test]
fn set_when_the_file_has_a_value_of_the_wrong_type_should_replace_it_and_tell_nobody_about_the_default() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    fs::write(folder.path().join("settings.json"), r#"{ "editor.size": "large" }"#).expect("the file can be written");
    let context = start(folder.path());
    let told_count = Rc::new(Cell::new(0));
    let heard_count = Rc::clone(&told_count);
    let _subscription = context.update(|app| app.observe_global::<SettingsRegistry>(move |_| heard_count.set(heard_count.get() + 1)));

    // Act
    choose(&context, &SIZE, SIZE.default);

    // Assert
    assert_eq!(file_in(folder.path()), json!({ "editor.size": 10 }));
    assert_eq!(told_count.get(), 0);
}

/// The observers are told of real changes only, so not of a file that says what holds anyway.
#[test]
fn start_when_the_file_changes_no_registered_value_should_tell_nobody() {
    for text in [r#"{ "editor.size": 10, "unknown.name": 1 }"#, r#"{ "editor.size": "large" }"#, "{}"] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        fs::write(folder.path().join("settings.json"), text).expect("the file can be written");
        let context = TestAppContext::single();
        context.update(|app| SettingsRegistry::register(app, &SIZE)).expect("the name is new");
        let told_count = Rc::new(Cell::new(0));
        let heard_count = Rc::clone(&told_count);
        let _subscription = context.update(|app| app.observe_global::<SettingsRegistry>(move |_| heard_count.set(heard_count.get() + 1)));

        // Act
        context.update(|app| SettingsRegistry::start(app, Some(folder.path().to_path_buf())));

        // Assert
        context.run_until_parked();
        assert_eq!(told_count.get(), 0, "{text}");
    }
}

#[test]
fn register_when_the_file_that_was_read_has_a_value_of_the_wrong_type_should_give_the_default() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    fs::write(folder.path().join("settings.json"), r#"{ "editor.late": "large" }"#).expect("the file can be written");
    let context = start(folder.path());
    let late = Setting { name: "editor.late", default: 3_u32, description: "A setting of a feature that is created late." };

    // Act
    let registered = context.update(|app| SettingsRegistry::register(app, &late));

    // Assert
    assert_eq!(registered, Ok(()));
    assert_eq!(context.read(|app| SettingsRegistry::get(app, &late)), 3);
}

/// JSON has only texts as names, so a map with lists as keys cannot be kept.
#[test]
fn set_when_the_value_cannot_be_kept_should_change_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let context = start(folder.path());
    let setting: Setting<HashMap<Vec<u32>, u32>> = Setting { name: "editor.map", default: HashMap::new(), description: "A map." };

    // Act
    context.update(|app| SettingsRegistry::set(app, &setting, HashMap::from([(vec![1], 2)])));

    // Assert
    context.executor().advance_clock(WRITE_DELAY * 2);
    assert_eq!(context.read(|app| SettingsRegistry::get(app, &setting)), HashMap::new());
    assert_eq!(file_in(folder.path()), Value::Null);
}
