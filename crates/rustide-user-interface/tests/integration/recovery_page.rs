//! Integration tests for the page `Environment > AutoRecover` of the options window (OPTENV-003, RECOVER-060), and for the number box with arrows and a unit
//! that it brings (OPTIONS-044).

use gpui::VisualTestContext;
use rustide_user_interface::{KEEP_UNSAVED_WORK, register_options_entry, register_recovery_page};
use serde_json::{Value, json};

use crate::options_shell::{OptionsShell, bounds_of, click, drawn, entry_of, find, press};

/// The name of the setting with the minutes.
const INTERVAL: &str = "recovery.interval-minutes";

/// The name of the setting with the days.
const DAYS: &str = "recovery.days-kept";

/// The page.
const PAGE: &str = "environment.autorecover";

/// Returns a shell with the page and a settings file that holds `settings`.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_page(settings: &Value) -> Result<OptionsShell, String> {
    let shell = OptionsShell::with_settings(settings)?;
    shell.shell.context.update(|app| {
        register_options_entry(app, entry_of("environment", "Environment", None, Some(400))).map_err(|error| error.to_string())?;
        register_recovery_page(app).map_err(|error| error.to_string())
    })?;
    Ok(shell)
}

/// Returns the numbers that the page of `shell` shows for the minutes and the days.
fn numbers(shell: &OptionsShell) -> [Value; 2] {
    [INTERVAL, DAYS].map(|name| shell.control_field(name, "value"))
}

/// Covers OPTENV-003 and OPTIONS-081: the page has the three settings with their labels, units and limits, and they are the user's alone.
#[test]
fn register_recovery_page_when_called_should_put_the_settings_on_it() {
    // Arrange
    let shell = shell_with_page(&Value::Null).expect("the shell can be set up");

    // Act
    shell.open_at(PAGE);

    // Assert
    let read = |name: &str| ["label", "value", "unit", "minimum", "maximum", "isEnabled"].map(|field| shell.control_field(name, field));
    let keep = shell.control(&KEEP_UNSAVED_WORK);
    assert_eq!((keep.get("label"), keep.get("value")), (Some(&json!("Save AutoRecover information every:")), Some(&json!(true))));
    assert_eq!(read(INTERVAL), [json!("Interval:"), json!(5), json!("minutes"), json!(1), json!(60), json!(true)]);
    assert_eq!(read(DAYS), [json!("Keep AutoRecover information for:"), json!(7), json!("days"), json!(1), json!(365), json!(true)]);
    let listed = shell.shell.state("options.settings");
    for name in [KEEP_UNSAVED_WORK.name, INTERVAL, DAYS] {
        assert_eq!(find(&listed, "name", name).get("isForUserOnly"), Some(&json!(true)), "{name}");
    }
}

/// Covers RECOVER-060: without copies the numbers mean nothing, except that what was left behind is still kept for some days.
#[test]
fn set_value_when_copies_are_switched_off_should_disable_the_interval_only() {
    // Arrange
    let shell = shell_with_page(&Value::Null).expect("the shell can be set up");
    shell.open_at(PAGE);

    // Act
    shell.choose(&KEEP_UNSAVED_WORK, false);

    // Assert
    assert_eq!([INTERVAL, DAYS].map(|name| shell.control_field(name, "isEnabled")), [json!(false), json!(true)]);
}

/// Covers OPTIONS-044: Up and Down add and take away one, never past the limits, and OK keeps the number.
#[test]
fn simulate_keystrokes_when_up_or_down_is_pressed_in_the_box_should_take_a_step() {
    // Arrange
    let mut shell = shell_with_page(&json!({ INTERVAL: 59, DAYS: 2 })).expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows(PAGE);

    // Act
    click(&mut window, &format!("options-box-{INTERVAL}"));
    press(&mut window, "up up up");
    click(&mut window, &format!("options-box-{DAYS}"));
    press(&mut window, "down down down");
    let at_the_limits = numbers(&shell);
    press(&mut window, "up");
    let after_one_up = numbers(&shell);
    press(&mut window, "enter");
    shell.settle();

    // Assert
    assert_eq!((at_the_limits, after_one_up), ([json!(60), json!(1)], [json!(60), json!(2)]));
    assert_eq!(shell.on_disk().get(INTERVAL), Some(&json!(60)));
}

/// Covers OPTIONS-044: the arrows stand above each other at the right end of the box, the unit stands behind it, and a click takes a step. What is no number
/// cannot take one, and one outside the limits goes to the nearest.
#[test]
fn simulate_click_when_an_arrow_is_clicked_should_take_a_step() {
    // Arrange
    let mut shell = shell_with_page(&Value::Null).expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows(PAGE);
    let [up, down] = ["up", "down"].map(|arrow| format!("options-step-{arrow}-{INTERVAL}"));
    let number_box = drawn(&mut window, &format!("options-box-{INTERVAL}"));
    let [up_bounds, down_bounds] = [&up, &down].map(|selector| drawn(&mut window, selector));
    let unit = drawn(&mut window, &format!("options-unit-{INTERVAL}"));

    // Act
    click(&mut window, &up);
    click(&mut window, &up);
    let after_two_up = shell.control_field(INTERVAL, "value");
    click(&mut window, &down);
    let after_one_down = shell.control_field(INTERVAL, "value");
    shell.set(INTERVAL, "900");
    click(&mut window, &down);
    let from_outside = shell.control_field(INTERVAL, "value");
    shell.set(INTERVAL, "many");
    click(&mut window, &down);

    // Assert
    assert!(up_bounds.bottom() <= down_bounds.top() && down_bounds.bottom() <= number_box.bottom(), "{up_bounds:?} {down_bounds:?} {number_box:?}");
    assert!(up_bounds.left() > number_box.center().x && up_bounds.right() <= number_box.right() && number_box.right() < unit.left());
    assert_eq!([after_two_up, after_one_down, from_outside], [json!(7), json!(6), json!(60)]);
    assert_eq!(shell.control_field(INTERVAL, "value"), json!("many"));
}

/// Covers OPTIONS-044: the arrows of a disabled box do nothing.
#[test]
fn simulate_click_when_the_box_is_disabled_should_change_nothing() {
    // Arrange
    let mut shell = shell_with_page(&json!({ KEEP_UNSAVED_WORK.name: false })).expect("the shell can be set up");
    let (_main_window, mut window): (VisualTestContext, VisualTestContext) = shell.open_windows(PAGE);

    // Act
    click(&mut window, &format!("options-step-up-{INTERVAL}"));

    // Assert
    assert_eq!(numbers(&shell), [json!(5), json!(7)]);
    assert!(bounds_of(&mut window, &format!("options-step-up-{DAYS}")).is_some());
}
