//! Integration tests for [`SettingsRegistry`] (ADR 0004): registering, reading, changing and being told of changes, and what becomes of them on disk. Every
//! settings file is in a temporary folder.

use std::{cell::RefCell, fs, io, path::Path, rc::Rc, time::Duration};

use gpui::{SHUTDOWN_TIMEOUT, TestAppContext, TestDispatcher};
use rustide_user_interface::{Setting, SettingsRegistry};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A setting that is on or off.
const IS_ON: Setting<bool> = Setting { name: "explorer.is-on", default: false, description: "Whether it is on." };

/// Another setting that is on or off, and on when the user never chose.
const IS_LARGE: Setting<bool> = Setting { name: "explorer.is-large", default: true, description: "Whether it is large." };

/// A setting that is a whole number that is not negative.
const SIZE: Setting<u32> = Setting { name: "editor.size", default: 10, description: "The size." };

/// What a setting with a list of choices allows: the type of its value has one variant for each, and the name in the settings file comes from the variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Side {
    /// On the left.
    LeftSide,
    /// On the right.
    RightSide,
}

/// What a setting with limits allows: the type of its value refuses everything outside them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u16")]
struct Width(u16);

impl TryFrom<u16> for Width {
    type Error = String;

    fn try_from(value: u16) -> Result<Self, Self::Error> {
        if (40..=500).contains(&value) { Ok(Self(value)) } else { Err(format!("{value} is not from 40 to 500")) }
    }
}

/// A setting with a list of choices.
const SIDE: Setting<Side> = Setting { name: "explorer.side", default: Side::LeftSide, description: "Where it is." };

/// A setting with limits.
const WIDTH: Setting<Width> = Setting { name: "explorer.width", default: Width(60), description: "How wide it is." };

/// Longer than it takes until a change is written while Rustide runs.
const LONG_ENOUGH: Duration = Duration::from_secs(10);

/// Starts Rustide's settings with the file in `folder`, with [`IS_ON`], [`IS_LARGE`] and [`SIZE`] registered. Nothing is read yet.
fn start(folder: &Path) -> TestAppContext {
    start_with_seed(folder, 0)
}

/// Does what [`start`] does. Work that waits at the same time runs in an order that depends on `seed`.
fn start_with_seed(folder: &Path, seed: u64) -> TestAppContext {
    let context = TestAppContext::build(TestDispatcher::new(seed), None);
    let registered = context.update(|app| {
        SettingsRegistry::start(app, Some(folder.to_path_buf()));
        SettingsRegistry::register(app, &IS_ON)?;
        SettingsRegistry::register(app, &IS_LARGE)?;
        SettingsRegistry::register(app, &SIZE)
    });
    assert_eq!(registered, Ok(()));
    context
}

/// Returns the values of [`IS_ON`], [`IS_LARGE`] and [`SIZE`].
fn values(context: &TestAppContext) -> (bool, bool, u32) {
    context.read(|app| (SettingsRegistry::get(app, &IS_ON), SettingsRegistry::get(app, &IS_LARGE), SettingsRegistry::get(app, &SIZE)))
}

/// Lets everything that waits happen, and enough time pass for changes to be written.
fn settle(context: &TestAppContext) {
    context.run_until_parked();
    context.executor().advance_clock(LONG_ENOUGH);
    context.run_until_parked();
}

/// Quits Rustide, which gives what is still due as long as it takes and no more than gpui allows.
fn quit(context: &TestAppContext) {
    context.executor().set_block_on_ticks(10_000..=10_000);
    context.quit();
}

/// Writes `text` as the settings file in `folder`.
///
/// # Errors
///
/// Returns why it could not be written.
fn write_file(folder: &Path, text: &str) -> io::Result<()> {
    fs::write(folder.join("settings.json"), text)
}

/// Returns what the settings file in `folder` holds, or null when there is none or it is not JSON.
fn file_in(folder: &Path) -> Value {
    fs::read(folder.join("settings.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

#[test]
fn register_when_names_are_new_should_list_them_sorted_with_their_descriptions_and_give_their_defaults() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let registered = context.update(|app| {
        SettingsRegistry::register(app, &IS_ON)?;
        SettingsRegistry::register(app, &IS_LARGE)?;
        SettingsRegistry::register(app, &SIZE)
    });

    // Assert
    assert_eq!(registered, Ok(()));
    assert_eq!(values(&context), (false, true, 10));
    let listed = context.read(SettingsRegistry::settings);
    assert_eq!(listed, [("editor.size", "The size."), ("explorer.is-large", "Whether it is large."), ("explorer.is-on", "Whether it is on.")]);
}

#[test]
fn settings_when_nothing_is_registered_should_be_empty() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let listed = context.read(SettingsRegistry::settings);

    // Assert
    assert_eq!(listed, []);
}

#[test]
fn register_when_the_name_is_taken_should_fail_and_keep_the_first() {
    // Arrange
    let context = TestAppContext::single();
    let second = Setting { name: IS_ON.name, default: true, description: "Something else." };
    context.update(|app| SettingsRegistry::register(app, &IS_ON)).expect("the name is new");
    context.update(|app| SettingsRegistry::set(app, &IS_ON, true));

    // Act
    let result = context.update(|app| SettingsRegistry::register(app, &second));

    // Assert
    assert_eq!(result, Err("explorer.is-on"));
    assert_eq!(context.read(SettingsRegistry::settings), [("explorer.is-on", "Whether it is on.")]);
    assert!(context.read(|app| SettingsRegistry::get(app, &IS_ON)), "the value chosen before stays");
}

/// A feature is told through gpui's observers of globals, as it is of the tool window in use, and only when a value changed.
#[test]
fn set_when_the_value_changes_should_take_effect_at_once_and_tell_the_observers() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let context = start(folder.path());
    settle(&context);
    let told: Rc<RefCell<Vec<bool>>> = Rc::default();
    let heard = Rc::clone(&told);
    let _subscription =
        context.update(|app| app.observe_global::<SettingsRegistry>(move |observer_app| heard.borrow_mut().push(SettingsRegistry::get(observer_app, &IS_ON))));

    // Act
    let at_once = context.update(|app| {
        SettingsRegistry::set(app, &IS_ON, true);
        SettingsRegistry::get(app, &IS_ON)
    });

    // Assert
    let after_the_change = told.borrow().clone();
    settle(&context);
    let after_writing = told.borrow().clone();
    context.update(|app| SettingsRegistry::set(app, &IS_ON, true));
    settle(&context);
    assert!(at_once);
    assert_eq!(after_the_change, [true]);
    assert_eq!(after_writing, [true], "writing it changes nothing that anyone shows");
    assert_eq!(*told.borrow(), [true], "the same value again is no change");
}

/// The file is read in the background: starting leaves the defaults, and the observers are told when the file's values are there.
#[test]
fn start_when_there_is_a_file_should_give_its_values_once_it_was_read_and_tell_the_observers() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    write_file(folder.path(), r#"{ "explorer.is-on": true, "explorer.is-large": false, "editor.size": 12, "unknown.name": "kept" }"#)
        .expect("the file can be written");
    let context = start(folder.path());
    let told: Rc<RefCell<Vec<bool>>> = Rc::default();
    let heard = Rc::clone(&told);
    let _subscription =
        context.update(|app| app.observe_global::<SettingsRegistry>(move |observer_app| heard.borrow_mut().push(SettingsRegistry::get(observer_app, &IS_ON))));
    let before = values(&context);

    // Act
    context.run_until_parked();

    // Assert
    assert_eq!(before, (false, true, 10), "until the file was read the defaults hold");
    assert_eq!(values(&context), (true, false, 12));
    assert_eq!(told.borrow().last(), Some(&true));
}

/// Features register when they are created, which may be after the file was read.
#[test]
fn register_when_the_file_was_read_before_should_give_the_value_in_the_file() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    write_file(folder.path(), r#"{ "editor.size": 12 }"#).expect("the file can be written");
    let context = TestAppContext::single();
    context.update(|app| SettingsRegistry::start(app, Some(folder.path().to_path_buf())));
    settle(&context);

    // Act
    let registered = context.update(|app| SettingsRegistry::register(app, &SIZE));

    // Assert
    assert_eq!(registered, Ok(()));
    assert_eq!(context.read(|app| SettingsRegistry::get(app, &SIZE)), 12);
}

/// The order in which the application starts the settings and creates its features makes no difference.
#[test]
fn start_when_settings_were_registered_and_changed_before_should_read_the_others_and_write_the_changed_one() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    write_file(folder.path(), r#"{ "explorer.is-on": false, "editor.size": 12 }"#).expect("the file can be written");
    let context = TestAppContext::single();
    let registered = context.update(|app| {
        SettingsRegistry::register(app, &IS_ON)?;
        SettingsRegistry::register(app, &IS_LARGE)?;
        SettingsRegistry::register(app, &SIZE)
    });
    context.update(|app| SettingsRegistry::set(app, &IS_ON, true));

    // Act
    context.update(|app| SettingsRegistry::start(app, Some(folder.path().to_path_buf())));

    // Assert
    settle(&context);
    assert_eq!(registered, Ok(()));
    assert_eq!(values(&context), (true, true, 12));
    assert_eq!(file_in(folder.path()), json!({ "explorer.is-on": true, "editor.size": 12 }));
}

#[test]
fn get_when_the_value_in_the_file_has_the_wrong_type_should_give_the_default_and_leave_the_file_alone() {
    let cases = [
        ("text for a number", r#"{ "explorer.is-on": true, "editor.size": "12" }"#),
        ("a negative number", r#"{ "explorer.is-on": true, "editor.size": -12 }"#),
        ("a fraction", r#"{ "explorer.is-on": true, "editor.size": 12.5 }"#),
        ("a number that is too large", r#"{ "explorer.is-on": true, "editor.size": 4294967296 }"#),
        ("a list", r#"{ "explorer.is-on": true, "editor.size": [12] }"#),
        ("an object", r#"{ "explorer.is-on": true, "editor.size": { "value": 12 } }"#),
        ("null", r#"{ "explorer.is-on": true, "editor.size": null }"#),
    ];

    for (case, text) in cases {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        write_file(folder.path(), text).expect("the file can be written");
        let context = start(folder.path());

        // Act
        settle(&context);

        // Assert
        assert_eq!(values(&context), (true, true, 10), "case: {case}: the other names still count");
        assert_eq!(fs::read_to_string(folder.path().join("settings.json")).ok().as_deref(), Some(text), "case: {case}");
    }
}

/// The type of a setting's value says what it allows, so a name that is no choice and a number outside the limits count like a value of the wrong type.
#[test]
fn get_when_the_value_in_the_file_is_not_allowed_should_give_the_default_and_leave_the_file_alone() {
    let cases = [
        ("the last choice, the smallest number", json!("right-side"), json!(40), (Side::RightSide, Width(40))),
        ("the first choice, the largest number", json!("left-side"), json!(500), (Side::LeftSide, Width(500))),
        ("an unknown name, a number that is too small", json!("top-side"), json!(39), (Side::LeftSide, Width(60))),
        ("another case, a number that is too large", json!("Right-Side"), json!(501), (Side::LeftSide, Width(60))),
        ("the name in the code, a negative number", json!("RightSide"), json!(-40), (Side::LeftSide, Width(60))),
        ("no text, no number", json!(1), json!("100"), (Side::LeftSide, Width(60))),
        ("a choice beside a wrong number", json!("right-side"), json!(0), (Side::RightSide, Width(60))),
    ];

    for (case, side, width, expected) in cases {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let text = json!({ "explorer.side": side, "explorer.width": width }).to_string();
        write_file(folder.path(), &text).expect("the file can be written");
        let context = start(folder.path());
        let registered = context.update(|app| SettingsRegistry::register(app, &SIDE).and_then(|()| SettingsRegistry::register(app, &WIDTH)));

        // Act
        settle(&context);

        // Assert
        let values = context.read(|app| (SettingsRegistry::get(app, &SIDE), SettingsRegistry::get(app, &WIDTH)));
        assert_eq!(registered, Ok(()), "case: {case}");
        assert_eq!(values, expected, "case: {case}");
        assert_eq!(fs::read_to_string(folder.path().join("settings.json")).ok(), Some(text), "case: {case}");
    }
}

/// A choice is written under its name, so that a user can read and change it in the file.
#[test]
fn set_when_the_setting_has_choices_or_limits_should_write_the_name_and_the_number() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let context = start(folder.path());
    settle(&context);

    // Act
    context.update(|app| {
        SettingsRegistry::set(app, &SIDE, Side::RightSide);
        SettingsRegistry::set(app, &WIDTH, Width(500));
    });
    settle(&context);

    // Assert
    assert_eq!(file_in(folder.path()), json!({ "explorer.side": "right-side", "explorer.width": 500 }));
}

/// Nothing on the UI thread waits for the disk (AGENTS.md rule 24): the file is out of reach whenever the UI thread runs, and still it is read.
#[test]
fn start_when_there_is_a_file_should_read_it_in_the_background_only() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (path, hidden_path) = (folder.path().join("settings.json"), folder.path().join("hidden.json"));
    fs::write(&hidden_path, r#"{ "editor.size": 12 }"#).expect("the file can be written");

    // Act
    let context = start(folder.path());

    // Assert
    let scheduler = context.dispatcher.scheduler();
    loop {
        fs::rename(&hidden_path, &path).expect("the file can be renamed");
        while scheduler.tick_background_only() {}
        fs::rename(&path, &hidden_path).expect("the file is still there");
        if !scheduler.tick() {
            break;
        }
    }
    assert_eq!(values(&context), (false, true, 12));
}

/// Nothing on the UI thread waits for the disk (AGENTS.md rule 24): the file changes while background work runs, and never otherwise.
#[test]
fn set_when_called_should_write_soon_after_in_the_background_only() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let context = start(folder.path());
    settle(&context);

    // Act
    context.update(|app| SettingsRegistry::set(app, &IS_ON, true));

    // Assert
    assert_eq!(file_in(folder.path()), Value::Null, "the call itself writes nothing");
    let (scheduler, started_at) = (context.dispatcher.scheduler(), context.executor().now());
    loop {
        while scheduler.tick_background_only() {}
        let written = file_in(folder.path());
        let has_worked = scheduler.tick();
        assert_eq!(file_in(folder.path()), written, "the UI thread wrote it");
        if !has_worked && (written != Value::Null || !scheduler.advance_clock_to_next_timer()) {
            break;
        }
    }
    assert_eq!(file_in(folder.path()), json!({ "explorer.is-on": true }));
    assert!(context.executor().now().duration_since(started_at) <= LONG_ENOUGH, "it is written soon after");
}

/// A value equal to the default is written too, so that a later change of the default does not change the user's choice.
#[test]
fn set_when_the_default_is_chosen_again_should_write_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let context = start(folder.path());
    context.update(|app| SettingsRegistry::set(app, &IS_LARGE, false));
    settle(&context);
    let chosen = file_in(folder.path());

    // Act
    context.update(|app| SettingsRegistry::set(app, &IS_LARGE, true));

    // Assert
    settle(&context);
    assert_eq!(chosen, json!({ "explorer.is-large": false }), "a setting the user never changed is not written");
    assert_eq!(file_in(folder.path()), json!({ "explorer.is-large": true }));
}

#[test]
fn set_when_several_settings_change_quickly_should_write_the_last_value_of_each_and_keep_unknown_names() {
    for seed in 0..8 {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        write_file(folder.path(), r#"{ "unknown.name": { "list": [1, 2] }, "explorer.is-on": "of another type" }"#).expect("the file can be written");
        let context = start_with_seed(folder.path(), seed);
        context.run_until_parked();

        // Act
        for size in 20..30 {
            context.update(|app| SettingsRegistry::set(app, &SIZE, size));
            context.executor().tick();
        }
        context.update(|app| SettingsRegistry::set(app, &IS_LARGE, false));

        // Assert
        settle(&context);
        let expected = json!({ "unknown.name": { "list": [1, 2] }, "explorer.is-on": "of another type", "explorer.is-large": false, "editor.size": 29 });
        assert_eq!(file_in(folder.path()), expected, "seed {seed}: only the names that changed were replaced");
    }
}

/// What the user chose while the file was still being read counts, not what the file said.
#[test]
fn set_when_the_file_is_still_being_read_should_keep_the_users_choice() {
    for (case, steps_before) in [("before anything was read", 0), ("after one step", 1), ("after two steps", 2)] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        write_file(folder.path(), r#"{ "explorer.is-on": true, "editor.size": 12 }"#).expect("the file can be written");
        let context = start(folder.path());
        for _ in 0..steps_before {
            context.executor().tick();
        }

        // Act
        context.update(|app| SettingsRegistry::set(app, &SIZE, 20));

        // Assert
        settle(&context);
        assert_eq!(values(&context), (true, true, 20), "case: {case}");
        assert_eq!(file_in(folder.path()), json!({ "explorer.is-on": true, "editor.size": 20 }), "case: {case}");
    }
}

/// A user who turns an option back to what it was while the file is still being read has chosen it as well.
#[test]
fn set_when_changed_and_changed_back_while_the_file_is_read_should_keep_the_last_choice() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    write_file(folder.path(), r#"{ "explorer.is-on": true }"#).expect("the file can be written");
    let context = start(folder.path());

    // Act
    context.update(|app| {
        SettingsRegistry::set(app, &IS_ON, true);
        SettingsRegistry::set(app, &IS_ON, false);
    });

    // Assert
    settle(&context);
    assert_eq!(values(&context), (false, true, 10));
    assert_eq!(file_in(folder.path()), json!({ "explorer.is-on": false }));
}

/// A write that is still due when Rustide exits happens before it does, in the time gpui allows, whatever runs at that moment.
#[test]
fn set_when_rustide_exits_before_the_change_was_written_should_write_it_first() {
    for seed in 0..8 {
        for (case, reads_first, steps_before) in [("right after the change", true, 0), ("a step later", true, 1), ("while the file is being read", false, 0)] {
            // Arrange
            let folder = tempfile::tempdir().expect("a temporary folder can be created");
            write_file(folder.path(), r#"{ "explorer.is-large": false, "unknown.name": 1 }"#).expect("the file can be written");
            let context = start_with_seed(folder.path(), seed);
            if reads_first {
                settle(&context);
            }
            context.update(|app| {
                SettingsRegistry::set(app, &IS_ON, true);
                SettingsRegistry::set(app, &SIZE, 20);
            });
            for _ in 0..steps_before {
                context.executor().tick();
            }
            let exits_at = context.executor().now();

            // Act
            quit(&context);

            // Assert
            let expected = json!({ "explorer.is-large": false, "explorer.is-on": true, "editor.size": 20, "unknown.name": 1 });
            assert_eq!(file_in(folder.path()), expected, "seed {seed}, case: {case}");
            assert!(context.executor().now().duration_since(exits_at) < SHUTDOWN_TIMEOUT, "seed {seed}, case: {case}: it does not wait for its usual time");
        }
    }
}

#[test]
fn start_when_rustide_exits_without_a_change_should_write_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let context = start(folder.path());
    settle(&context);

    // Act
    quit(&context);

    // Assert
    assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(0), "not even a file with the defaults");
}

#[test]
fn start_when_rustide_starts_again_should_give_what_was_chosen_before() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let settings_folder = folder.path().join("not-there-yet").join("Rustide");
    let first = start(&settings_folder);
    settle(&first);
    first.update(|app| {
        SettingsRegistry::set(app, &IS_ON, true);
        SettingsRegistry::set(app, &SIZE, 20);
    });
    quit(&first);

    // Act
    let second = start(&settings_folder);

    // Assert
    settle(&second);
    assert_eq!(values(&second), (true, true, 20));
}

/// Two running instances do not undo each other's choices, but each sees the other's only after a restart.
#[test]
fn set_when_two_instances_change_different_settings_should_keep_both_changes() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (first, second) = (start(folder.path()), start(folder.path()));
    settle(&first);
    settle(&second);

    // Act
    first.update(|app| SettingsRegistry::set(app, &IS_ON, true));
    settle(&first);
    second.update(|app| SettingsRegistry::set(app, &SIZE, 20));
    settle(&second);
    first.update(|app| SettingsRegistry::set(app, &IS_LARGE, false));
    settle(&first);

    // Assert
    let after_a_restart = start(folder.path());
    settle(&after_a_restart);
    assert_eq!(file_in(folder.path()), json!({ "explorer.is-on": true, "explorer.is-large": false, "editor.size": 20 }));
    assert_eq!((values(&first), values(&second)), ((true, false, 10), (false, true, 20)));
    assert_eq!(values(&after_a_restart), (true, false, 20));
}

#[test]
fn start_when_the_file_is_broken_should_keep_it_aside_and_go_on_with_the_defaults() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let text = r#"{ "explorer.is-on": true, "editor.size": "#;
    write_file(folder.path(), text).expect("the file can be written");

    // Act
    let context = start(folder.path());

    // Assert
    settle(&context);
    let after_start = (values(&context), folder.path().join("settings.json").exists());
    context.update(|app| SettingsRegistry::set(app, &SIZE, 20));
    settle(&context);
    assert_eq!(after_start, ((false, true, 10), false));
    assert_eq!(values(&context), (false, true, 20));
    assert_eq!(file_in(folder.path()), json!({ "editor.size": 20 }));
    assert_eq!(fs::read_to_string(folder.path().join("settings.broken.json")).ok().as_deref(), Some(text));
}

/// When the file cannot be read or written, Rustide goes on with the values in memory.
#[test]
fn set_when_the_file_cannot_be_read_or_written_should_change_the_value_in_memory() {
    for (case, blocks_folder) in [("a folder has the file's name", false), ("a file has the folder's name", true)] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let settings_folder = folder.path().join("Rustide");
        if blocks_folder {
            fs::write(&settings_folder, "a file, not a folder").expect("the file can be written");
        } else {
            fs::create_dir_all(settings_folder.join("settings.json")).expect("the folder can be created");
        }
        let context = start(&settings_folder);
        settle(&context);

        // Act
        context.update(|app| SettingsRegistry::set(app, &SIZE, 20));

        // Assert
        settle(&context);
        assert_eq!(values(&context), (false, true, 20), "case: {case}");
        quit(&context);
        assert_eq!(settings_folder.is_file(), blocks_folder, "case: {case}: what was there still is");
        assert_eq!(settings_folder.join("settings.json").is_dir(), !blocks_folder, "case: {case}");
    }
}

/// Without a folder, as on a machine that names none and in tests that start no settings at all, the values are in memory only.
#[test]
fn set_when_there_is_no_folder_should_change_the_value_in_memory() {
    for starts in [true, false] {
        // Arrange
        let context = TestAppContext::single();
        if starts {
            context.update(|app| SettingsRegistry::start(app, None));
        }
        let registered = context.update(|app| SettingsRegistry::register(app, &SIZE));

        // Act
        context.update(|app| SettingsRegistry::set(app, &SIZE, 20));

        // Assert
        settle(&context);
        assert_eq!(registered, Ok(()), "starts: {starts}");
        assert_eq!(context.read(|app| SettingsRegistry::get(app, &SIZE)), 20, "starts: {starts}");
        quit(&context);
    }
}
