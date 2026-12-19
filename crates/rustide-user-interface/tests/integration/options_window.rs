//! Integration tests for the options window through its commands and its state (specs/options/options-window.md), without any window on the screen
//! (OPTIONS-085): opening and closing, the tree, and what becomes of changes.

use std::{cell::RefCell, fs, rc::Rc};

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, ExitProgress, Setting, SettingsRegistry, StateRegistry, exit_progress, exit_rustide};
use serde_json::{Value, json};

use crate::options_shell::{IS_DEEP, IS_FAST, IS_HIDDEN, IS_LARGE, IS_LOUD, IS_ON, IS_PRECISE, IS_TRACKING, OptionsShell};

/// The commands that only mean something while the window is open, each with arguments that fit the test's pages.
const COMMANDS_OF_THE_OPEN_WINDOW: [(&str, &[(&str, &str)]); 6] = [
    ("options.select-page", &[("page", "alpha.general")]),
    ("options.expand-section", &[("section", "beta")]),
    ("options.collapse-section", &[("section", "alpha")]),
    ("options.set-value", &[("setting", "test.is-on"), ("value", "true")]),
    ("options.accept", &[]),
    ("options.cancel", &[]),
];

/// Returns whether `outcome` says that the command did not run, and why.
fn has_failed(outcome: &CommandOutcome) -> bool {
    matches!(outcome, CommandOutcome::Failed { message } if !message.is_empty())
}

/// Covers OPTIONS-001, OPTIONS-003, OPTIONS-083 and OPTIONS-085.
#[test]
fn open_when_called_for_the_first_time_should_show_the_first_page() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");
    let before = shell.window_state();

    // Act
    let outcome = shell.run("tools.options", &[]);

    // Assert
    assert_eq!((before, outcome), (Value::Null, CommandOutcome::Completed));
    assert_eq!((shell.window_field("selected"), shell.window_field("page")), (json!("alpha.general"), json!("alpha.general")));
}

/// Covers OPTIONS-002: the page is shown, and everything it is in is expanded.
#[test]
fn open_when_a_page_is_named_should_select_it_and_expand_what_it_is_in() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");

    // Act
    let outcome = shell.open_at("beta.deep.long");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((shell.window_field("selected"), shell.window_field("page")), (json!("beta.deep.long"), json!("beta.deep.long")));
    let expanded = ["beta", "beta.deep", "gamma"].map(|id| shell.entry(id).get("isExpanded").cloned().unwrap_or_default());
    assert_eq!(expanded, [json!(true), json!(true), json!(false)]);
    assert_eq!(shell.entry("beta.last").get("isExpanded"), Some(&Value::Null), "a page has nothing to expand");
}

/// Covers OPTIONS-002, and OPTIONS-004 for the window that is open already.
#[test]
fn open_when_the_page_is_unknown_should_say_so_and_change_nothing() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");

    // Act
    let while_closed = shell.open_at("alpha.nothing");
    let state_while_closed = shell.window_state();
    shell.open_at("beta.last");
    let state_before = shell.window_state();
    let while_open = shell.open_at("alpha.nothing");

    // Assert
    assert!(has_failed(&while_closed) && has_failed(&while_open), "{while_closed:?}, {while_open:?}");
    assert_eq!(state_while_closed, Value::Null);
    assert_eq!(shell.window_state(), state_before);
}

/// Covers OPTIONS-003 and OPTIONS-021: the page and what is expanded are kept while Rustide runs, however the window is closed, and what is changed is not.
#[test]
fn open_when_the_window_was_closed_before_should_show_the_last_page_and_the_same_sections() {
    for close in ["options.accept", "options.cancel"] {
        // Arrange
        let shell = OptionsShell::new().expect("the shell can be set up");
        shell.open_at("beta.deep.long");
        shell.run("options.collapse-section", &[("section", "alpha")]);
        shell.run("options.expand-section", &[("section", "gamma")]);
        let expanded = || ["alpha", "beta", "beta.deep", "gamma"].map(|id| shell.entry(id).get("isExpanded").cloned().unwrap_or_default());
        let expanded_before = expanded();
        shell.run(close, &[]);
        let state_between = shell.window_state();

        // Act
        shell.run("tools.options", &[]);

        // Assert
        assert_eq!(state_between, Value::Null, "{close}");
        assert_eq!(shell.window_field("selected"), json!("beta.deep.long"), "{close}");
        assert_eq!(expanded_before, [json!(false), json!(true), json!(true), json!(true)], "{close}");
        assert_eq!(expanded(), expanded_before, "{close}");
    }
}

/// Covers OPTIONS-004: the window that is open goes to the page, or stays where it is, and keeps the changes made so far.
#[test]
fn open_when_the_window_is_open_should_go_to_the_page_and_keep_the_changes() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");
    shell.open_at("alpha.general");
    shell.choose(&IS_ON, true);

    // Act
    shell.open_at("alpha.restarting");
    let after_a_page = shell.window_field("page");
    shell.run("tools.options", &[]);
    let after_no_page = shell.window_field("page");
    shell.open_at("alpha.general");

    // Assert
    assert_eq!((after_a_page, after_no_page), (json!("alpha.restarting"), json!("alpha.restarting")));
    assert_eq!((shell.shown(&IS_ON), shell.in_force(&IS_ON)), ((Some(true), Some(true)), false));
}

/// Covers OPTIONS-022: a section or group shows its first page, which can be in a group inside it, and stays selected.
#[test]
fn select_page_when_a_section_or_group_is_selected_should_show_its_first_page() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");
    shell.run("tools.options", &[]);

    for (id, page) in [("beta", "beta.deep.long"), ("beta.deep", "beta.deep.long"), ("alpha", "alpha.general"), ("beta.last", "beta.last")] {
        // Act
        let outcome = shell.run("options.select-page", &[("page", id)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{id}");
        assert_eq!((shell.window_field("selected"), shell.window_field("page")), (json!(id), json!(page)));
        assert_eq!(shell.window_field("notice"), Value::Null, "{id}");
    }
}

/// Covers OPTIONS-022: expanding and collapsing changes neither the page nor what is selected.
#[test]
fn expand_and_collapse_when_run_should_leave_the_page() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");
    shell.open_at("alpha.restarting");
    let is_expanded = |id: &str| shell.entry(id).get("isExpanded").cloned().unwrap_or_default();
    let before = [is_expanded("alpha"), is_expanded("beta")];

    // Act
    let collapsed = shell.run("options.collapse-section", &[("section", "alpha")]);
    let expanded = shell.run("options.expand-section", &[("section", "beta")]);
    let of_a_page = shell.run("options.expand-section", &[("section", "beta.last")]);

    // Assert
    assert_eq!((collapsed, expanded), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!((before, [is_expanded("alpha"), is_expanded("beta")]), ([json!(true), json!(false)], [json!(false), json!(true)]));
    assert_eq!(shell.window_field("page"), json!("alpha.restarting"));
    assert!(has_failed(&of_a_page), "{of_a_page:?}");
}

/// Covers OPTIONS-023, OPTIONS-050 and OPTIONS-052: changes of several pages wait for OK, and then hold and are written.
#[test]
fn accept_when_settings_were_changed_on_several_pages_should_put_all_of_them_in_force() {
    // Arrange
    let shell = OptionsShell::with_settings(&json!({ "someone.else": [1, 2], "test.is-hidden": false })).expect("the shell can be set up");
    shell.open_at("alpha.general");

    // Act
    shell.choose(&IS_ON, true);
    shell.choose(&IS_LARGE, false);
    shell.run("options.select-page", &[("page", "beta.deep.long")]);
    shell.choose(&IS_DEEP, true);
    shell.run("options.select-page", &[("page", "alpha.general")]);
    let shown = [shell.shown(&IS_ON), shell.shown(&IS_LARGE)];
    shell.settle();
    let before_accepting = ([&IS_ON, &IS_LARGE, &IS_DEEP].map(|setting| shell.in_force(setting)), shell.on_disk());
    let outcome = shell.run("options.accept", &[]);
    let at_once = [&IS_ON, &IS_LARGE, &IS_DEEP].map(|setting| shell.in_force(setting));
    shell.settle();

    // Assert
    assert_eq!(shown, [(Some(true), Some(true)), (Some(false), Some(true))]);
    assert_eq!(before_accepting, ([false, true, false], json!({ "someone.else": [1, 2], "test.is-hidden": false })), "nothing takes effect before OK");
    assert_eq!((outcome, at_once), (CommandOutcome::Completed, [true, false, true]));
    assert_eq!(shell.window_state(), Value::Null);
    let expected = json!({ "someone.else": [1, 2], "test.is-hidden": false, "test.is-on": true, "test.is-large": false, "test.is-deep": true });
    assert_eq!(shell.on_disk(), expected, "only what was changed is written, and nothing is lost");
}

/// Covers OPTIONS-050: whoever follows the settings never sees some of the changes without the others.
#[test]
fn accept_when_several_settings_were_changed_should_put_them_in_force_together() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");
    let seen: Rc<RefCell<Vec<(bool, bool)>>> = Rc::default();
    let seeing = Rc::clone(&seen);
    let _subscription = shell.shell.context.update(|app| {
        app.observe_global::<SettingsRegistry>(move |observer_app| {
            seeing.borrow_mut().push((SettingsRegistry::get(observer_app, &IS_ON), SettingsRegistry::get(observer_app, &IS_LARGE)));
        })
    });
    shell.open_at("alpha.general");
    shell.choose(&IS_ON, true);
    shell.choose(&IS_LARGE, false);
    let seen_before = seen.borrow().clone();

    // Act
    shell.run("options.accept", &[]);

    // Assert
    assert_eq!(seen_before, []);
    let seen_after = seen.borrow().clone();
    assert!(!seen_after.is_empty() && seen_after.iter().all(|values| *values == (true, false)), "{seen_after:?}");
}

/// Covers OPTIONS-050: OK without a change, also after switching there and back, writes nothing, not even a file.
#[test]
fn accept_when_nothing_is_changed_should_write_nothing() {
    for settings in [Value::Null, json!({ "test.is-large": false })] {
        // Arrange
        let shell = OptionsShell::with_settings(&settings).expect("the shell can be set up");
        let bytes_before = fs::read(shell.settings_file()).ok();
        shell.open_at("alpha.general");
        shell.choose(&IS_ON, true);
        shell.choose(&IS_ON, false);
        let shown = shell.shown(&IS_ON);

        // Act
        shell.run("options.accept", &[]);
        shell.settle();

        // Assert
        assert_eq!(shown, (Some(false), Some(false)), "it is as it was: {settings}");
        assert_eq!(fs::read(shell.settings_file()).ok(), bytes_before, "{settings}");
    }
}

/// Covers OPTIONS-050 and ADR 0004, point 5: the default is written when the user chose it, so that another default later does not change the choice.
#[test]
fn accept_when_a_setting_is_changed_to_its_default_should_write_it() {
    // Arrange
    let shell = OptionsShell::with_settings(&json!({ "test.is-large": false })).expect("the shell can be set up");
    shell.open_at("alpha.general");
    let shown_before = shell.shown(&IS_LARGE);

    // Act
    shell.choose(&IS_LARGE, true);
    shell.run("options.accept", &[]);
    shell.settle();

    // Assert
    assert_eq!(shown_before, (Some(false), Some(false)), "OPTIONS-043: the value in force is shown");
    assert_eq!(shell.on_disk(), json!({ "test.is-large": true }));
}

/// Covers ADR 0004, point 5, for the window: what another Rustide or the user wrote to the file while the window was open stays.
#[test]
fn accept_when_the_file_was_changed_by_another_program_should_keep_its_changes() {
    // Arrange
    let shell = OptionsShell::with_settings(&json!({ "test.is-hidden": false })).expect("the shell can be set up");
    shell.open_at("alpha.general");
    shell.choose(&IS_ON, true);
    let written = json!({ "test.is-hidden": false, "test.is-deep": true, "another.setting": "value" });
    fs::write(shell.settings_file(), written.to_string()).expect("the file can be written");

    // Act
    shell.run("options.accept", &[]);
    shell.settle();

    // Assert
    assert_eq!(shell.on_disk(), json!({ "test.is-hidden": false, "test.is-deep": true, "another.setting": "value", "test.is-on": true }));
}

/// Covers OPTIONS-051: the changes of all pages are dropped, without a question, and what was changed elsewhere meanwhile is not taken back.
#[test]
fn cancel_when_settings_were_changed_should_drop_the_changes_and_nothing_else() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");
    shell.open_at("alpha.general");
    shell.choose(&IS_ON, true);
    shell.run("options.select-page", &[("page", "alpha.restarting")]);
    shell.choose(&IS_FAST, true);
    shell.shell.context.update(|app| SettingsRegistry::set(app, &IS_HIDDEN, false));

    // Act
    let outcome = shell.run("options.cancel", &[]);
    shell.settle();

    // Assert
    assert_eq!((outcome, shell.window_state()), (CommandOutcome::Completed, Value::Null));
    assert_eq!(shell.shell.state("shell.question").get("id"), Some(&Value::Null), "nothing is asked");
    assert_eq!([&IS_ON, &IS_FAST, &IS_HIDDEN].map(|setting| shell.in_force(setting)), [false, false, false]);
    assert_eq!(shell.on_disk(), json!({ "test.is-hidden": false }));
    shell.open_at("alpha.general");
    assert_eq!(shell.shown(&IS_ON), (Some(false), Some(false)), "nothing of it is left when the window opens again");
}

/// Covers OPTIONS-043: a setting that changes elsewhere shows its new value, unless the user has touched it in the window, and then the user's choice counts.
#[test]
fn options_window_when_a_setting_changes_elsewhere_should_show_it_unless_the_user_touched_it() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");
    shell.open_at("alpha.general");
    shell.choose(&IS_LARGE, false);
    let set = |setting: &Setting<bool>, is_on: bool| shell.shell.context.update(|app| SettingsRegistry::set(app, setting, is_on));

    // Act
    set(&IS_ON, true);
    set(&IS_LARGE, false);
    set(&IS_LARGE, true);
    let shown = [shell.shown(&IS_ON), shell.shown(&IS_LARGE)];
    let is_dependent_enabled = shell.control(&IS_LOUD).get("isEnabled").cloned();
    shell.run("options.accept", &[]);

    // Assert
    assert_eq!(shown, [(Some(true), Some(false)), (Some(false), Some(true))]);
    assert_eq!(is_dependent_enabled, Some(json!(true)));
    assert_eq!([&IS_ON, &IS_LARGE].map(|setting| shell.in_force(setting)), [true, false]);
}

/// Covers the edge case of a window that is open before the settings file was read: it shows the defaults and takes over the values when they arrive, except
/// where the user was faster.
#[test]
fn options_window_when_the_file_is_read_later_should_take_over_its_values_except_the_touched_ones() {
    // Arrange
    let settings = json!({ "test.is-on": true, "test.is-large": false, "test.is-tracking": true });
    let shell = OptionsShell::unread(&settings).expect("the shell can be set up");
    let (first, touched) = shell.shell.context.update(|app| {
        let mut run = |id: &'static str, arguments: &CommandArguments| CommandDispatcher::run(CommandId::new(id), arguments, app);
        run("tools.options", &CommandArguments::default().with("page", "alpha.general"));
        run("options.set-value", &CommandArguments::default().with("setting", IS_TRACKING.name).with("value", "true"));
        run("options.set-value", &CommandArguments::default().with("setting", IS_TRACKING.name).with("value", "false"));
        run("options.set-value", &CommandArguments::default().with("setting", IS_LARGE.name).with("value", "false"));
        (StateRegistry::read(app, "options.window"), SettingsRegistry::get(app, &IS_ON))
    });

    // Act
    shell.settle();

    // Assert
    assert!(first.is_some_and(|state| state.is_object()) && !touched, "the window is open before the file was read");
    assert_eq!(shell.shown(&IS_ON), (Some(true), Some(false)), "the file's value");
    assert_eq!(shell.shown(&IS_TRACKING).0, Some(false), "the user's choice");
    assert_eq!(shell.shown(&IS_LARGE).0, Some(false), "both agree");
}

/// Covers OPTIONS-041: a setting is enabled by what the window shows for the one it depends on, and keeps its value while it is disabled.
#[test]
fn set_value_when_another_setting_depends_on_it_should_enable_that_one_at_once() {
    for (parent, dependent, value) in [(&IS_ON, &IS_LOUD, true), (&IS_TRACKING, &IS_PRECISE, false)] {
        // Arrange
        let shell = OptionsShell::new().expect("the shell can be set up");
        shell.open_at("alpha.general");
        let is_enabled = || shell.control(dependent).get("isEnabled").cloned();
        let before = is_enabled();

        // Act
        let while_disabled = shell.choose(dependent, !value);
        let shown_while_disabled = shell.shown(dependent);
        shell.choose(parent, true);
        let after = is_enabled();
        let while_enabled = shell.choose(dependent, !value);
        shell.choose(parent, false);

        // Assert
        let name = dependent.name;
        assert!(has_failed(&while_disabled), "{name}: nobody can switch a control that is disabled: {while_disabled:?}");
        assert_eq!((shown_while_disabled, while_enabled), ((Some(value), Some(false)), CommandOutcome::Completed), "{name}");
        assert_eq!((before, after, is_enabled()), (Some(json!(false)), Some(json!(true)), Some(json!(false))), "{name}");
        assert_eq!(shell.shown(dependent).0, Some(!value), "{name}: the value still shows");
    }
}

/// What does not fit the window changes nothing in it (AGENTS.md rule 30).
#[test]
fn set_value_when_the_setting_or_the_value_does_not_fit_should_say_so_and_change_nothing() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");
    shell.open_at("alpha.general");
    let before = shell.window_state();
    let long_value = "true".repeat(100_000);

    for (setting, value) in [
        ("test.is-hidden", "true"),
        ("test.nothing", "true"),
        ("", "true"),
        ("test.is-on", ""),
        ("test.is-on", "yes"),
        ("test.is-on", "1"),
        ("test.is-on", "null"),
        ("test.is-on", "\"true\""),
        ("test.is-on", long_value.as_str()),
    ] {
        // Act
        let outcome = shell.run("options.set-value", &[("setting", setting), ("value", value)]);

        // Assert
        let start: String = value.chars().take(20).collect();
        assert!(has_failed(&outcome), "{setting:?}, {start:?}");
        assert_eq!(shell.window_state(), before, "{setting:?}, {start:?}");
    }
}

/// Without the window its commands have nothing to act on.
#[test]
fn run_when_the_window_is_closed_should_do_nothing_and_say_so() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");

    for (id, arguments) in COMMANDS_OF_THE_OPEN_WINDOW {
        // Act
        let outcome = shell.run(id, arguments);

        // Assert
        assert!(has_failed(&outcome), "{id}: {outcome:?}");
        assert_eq!(shell.window_state(), Value::Null, "{id}");
    }
    shell.settle();
    assert_eq!((shell.in_force(&IS_ON), shell.on_disk()), (false, Value::Null));
}

/// Covers OPTIONS-042: only a change of such a setting says that a restart is needed, and only with OK.
#[test]
fn accept_when_a_changed_setting_needs_a_restart_should_say_so_in_the_status_bar() {
    const RESTART: &str = "Some changes take effect after Rustide is restarted.";
    for (setting, page, close, is_expected) in [
        (&IS_FAST, "alpha.restarting", "options.accept", true),
        (&IS_FAST, "alpha.restarting", "options.cancel", false),
        (&IS_ON, "alpha.general", "options.accept", false),
    ] {
        // Arrange
        let shell = OptionsShell::new().expect("the shell can be set up");
        shell.open_at(page);
        shell.choose(setting, true);
        let status_before = shell.shell.status();

        // Act
        shell.run(close, &[]);

        // Assert
        assert_ne!(status_before, RESTART);
        assert_eq!(shell.shell.status() == RESTART, is_expected, "{}, {close}: {}", setting.name, shell.shell.status());
    }
}

/// Covers OPTIONS-055.
#[test]
fn accept_when_the_file_cannot_be_written_should_keep_the_choice_and_say_so() {
    // Arrange
    let shell = OptionsShell::new().expect("the shell can be set up");
    fs::create_dir_all(shell.settings_file()).expect("a folder can take the file's name");
    shell.open_at("alpha.general");
    shell.choose(&IS_ON, true);

    // Act
    shell.run("options.accept", &[]);
    shell.settle();

    // Assert
    assert!(shell.in_force(&IS_ON));
    assert_eq!(shell.shell.status(), "The settings could not be saved. They are lost when Rustide closes.");
}

/// Covers OPTIONS-006: exiting with the window open writes what was in force before, and nothing that the user was still choosing.
#[test]
fn exit_rustide_when_the_window_is_open_should_write_nothing_of_its_changes() {
    for has_windows in [false, true] {
        // Arrange
        let mut shell = OptionsShell::new().expect("the shell can be set up");
        if has_windows {
            shell.open_windows("alpha.general");
        } else {
            shell.open_at("alpha.general");
        }
        shell.choose(&IS_ON, true);
        let choice = shell.shown(&IS_ON);
        shell.shell.context.update(|app| SettingsRegistry::set(app, &IS_HIDDEN, false));

        // Act
        shell.shell.context.update(exit_rustide);
        shell.settle();

        // Assert
        assert_eq!(choice, (Some(true), Some(true)), "with windows: {has_windows}");
        assert_eq!(shell.shell.context.read(exit_progress), ExitProgress::Ended, "with windows: {has_windows}");
        assert_eq!(shell.on_disk(), json!({ "test.is-hidden": false }), "with windows: {has_windows}");
    }
}

/// Covers the edge case of a settings file that is edited by hand while Rustide runs: the window shows what is in force, and what is in the file counts from
/// the next start. A choice in the window does not bring the edited value in either.
#[test]
fn options_window_when_the_file_is_edited_by_hand_should_show_what_is_in_force() {
    // Arrange
    let shell = OptionsShell::with_settings(&json!({ "test.is-large": true })).expect("the shell can be set up");
    shell.open_at("alpha.general");
    let edited = json!({ "test.is-large": false, "test.is-on": true });

    // Act
    fs::write(shell.settings_file(), edited.to_string()).expect("the file can be written");
    shell.settle();
    let while_open = [shell.shown(&IS_LARGE), shell.shown(&IS_ON)];
    shell.run("options.cancel", &[]);
    shell.open_at("alpha.general");
    let when_opened_again = [shell.shown(&IS_LARGE), shell.shown(&IS_ON)];
    shell.choose(&IS_TRACKING, true);
    shell.run("options.accept", &[]);
    shell.settle();

    // Assert
    let as_at_the_start = [(Some(true), Some(false)), (Some(false), Some(false))];
    assert_eq!((while_open, when_opened_again), (as_at_the_start, as_at_the_start));
    assert_eq!([&IS_LARGE, &IS_ON, &IS_TRACKING].map(|setting| shell.in_force(setting)), [true, false, true]);
    assert_eq!(shell.on_disk(), json!({ "test.is-large": false, "test.is-on": true, "test.is-tracking": true }), "the file keeps what was edited");
    let next_start = OptionsShell::with_settings(&shell.on_disk()).expect("the shell can be set up");
    assert_eq!([&IS_LARGE, &IS_ON, &IS_TRACKING].map(|setting| next_start.in_force(setting)), [false, true, true]);
}
