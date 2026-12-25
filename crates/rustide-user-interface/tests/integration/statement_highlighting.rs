//! Integration tests for the setting that says whether the statements of the debugger are highlighted (OPTDEBUG-026).

use gpui::TestAppContext;
use rustide_user_interface::{HIGHLIGHT_STATEMENTS, SettingsRegistry, register_statement_highlighting};

/// Covers OPTDEBUG-026: the next statement and the breakpoints follow one setting, so each of their features registers it, and it is on at first.
#[test]
fn register_statement_highlighting_when_two_features_do_it_should_register_one_setting_that_is_on() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let registered = context.update(|app| [register_statement_highlighting(app), register_statement_highlighting(app)]);

    // Assert
    assert!(registered.iter().all(Result::is_ok), "{registered:?}");
    context.read(|app| {
        let names: Vec<&str> = SettingsRegistry::settings(app).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, [HIGHLIGHT_STATEMENTS.name]);
        assert!(SettingsRegistry::get(app, &HIGHLIGHT_STATEMENTS));
    });
}

/// Covers OPTDEBUG-026: a feature that is registered later keeps what the user chose.
#[test]
fn register_statement_highlighting_when_the_user_has_switched_it_off_should_leave_it_off() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| {
        register_statement_highlighting(app).expect("the setting can be registered");
        SettingsRegistry::set(app, &HIGHLIGHT_STATEMENTS, false);
    });

    // Act
    let registered = context.update(register_statement_highlighting);

    // Assert
    assert!(registered.is_ok(), "{registered:?}");
    assert!(!context.read(|app| SettingsRegistry::get(app, &HIGHLIGHT_STATEMENTS)));
}
