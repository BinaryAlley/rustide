//! Integration tests for the number boxes and the lists of the options window through its commands and its state (OPTENV-024, with OPTIONS-041 and
//! OPTIONS-054), without any window on the screen. How they are drawn and used with the mouse and the keys is in `options_dialog.rs`.

use rustide_commands::CommandOutcome;
use rustide_user_interface::{OptionsChoice, OptionsItem, OptionsPage, OptionsSetting, RegistrationError, SettingsRegistry, register_options_page};
use serde_json::{Value, json};

use crate::options_shell::{
    IS_LATE, IS_ON, LEVEL, LEVEL_LABEL, OptionsShell, PLANNED_CHOICE_LABEL, PLANNED_NUMBER_LABEL, REACH, TONE, TONES, TestLevel, TestTone, entry_of, find,
    flattened,
};

/// What the state says about a number box of the test feature whose input is wrong.
const WRONG_NUMBER_MESSAGE: &str = "Enter a whole number from 2 to 40.";

/// Returns the value of the setting with a list that is in force.
fn tone_in_force(shell: &OptionsShell) -> TestTone {
    shell.shell.context.read(|app| SettingsRegistry::get(app, &TONE))
}

/// Covers OPTENV-024, OPTIONS-052 and OPTIONS-083: a number box shows the number in force with the limits of its setting, takes every number within them, the
/// limits too, and OK puts it in force.
#[test]
fn set_value_when_a_number_is_within_the_limits_should_show_it_and_keep_it_with_ok() {
    for typed in ["2", "7", "07", "40"] {
        // Arrange
        let shell = OptionsShell::with_boxes().expect("the shell can be set up");
        shell.open_at("beta.boxes");
        let read = |field: &str| shell.control_field(LEVEL.name, field);
        let at_first = ["kind", "label", "value", "minimum", "maximum", "isChanged", "isEnabled", "isImplemented", "message"].map(read);

        // Act
        let outcome = shell.set(LEVEL.name, typed);
        let chosen = [read("value"), read("isChanged"), read("message")];
        let in_force_before_ok = shell.level_in_force(&LEVEL);
        let accepted = shell.run("options.accept", &[]);

        // Assert
        let number: u8 = typed.parse().expect("the test types numbers");
        let expected_at_first = [json!("number"), json!(LEVEL_LABEL), json!(10), json!(2), json!(40), json!(false), json!(true), json!(true), Value::Null];
        assert_eq!(at_first, expected_at_first, "{typed}");
        assert_eq!((outcome, accepted), (CommandOutcome::Completed, CommandOutcome::Completed), "{typed}");
        assert_eq!(chosen, [json!(number), json!(true), Value::Null], "{typed}");
        assert_eq!((in_force_before_ok, shell.level_in_force(&LEVEL)), (10, number), "{typed}");
        assert!(shell.window_state().is_null(), "{typed}");
    }
}

/// Covers OPTIONS-054 and OPTENV-024: what is typed stays in the box, the state says what is wrong with it, and OK saves nothing and keeps the window open
/// until the input is right.
#[test]
fn set_value_when_a_number_is_wrong_should_keep_the_text_and_refuse_ok() {
    for typed in ["", "abc", "1", "41", "7.5", " 7", "-3", "99999999999999999999999"] {
        // Arrange
        let shell = OptionsShell::with_boxes().expect("the shell can be set up");
        shell.open_at("beta.boxes");
        shell.set(TONE.name, "hard");

        // Act
        let outcome = shell.set(LEVEL.name, typed);
        let shown = ["value", "message", "isChanged"].map(|field| shell.control_field(LEVEL.name, field));
        let refused = shell.run("options.accept", &[]);
        let page_after_refusal = shell.window_field("page");
        let in_force_after_refusal = (shell.level_in_force(&LEVEL), tone_in_force(&shell));
        let corrected = shell.set(LEVEL.name, "7");
        let message_afterwards = shell.control_field(LEVEL.name, "message");
        let accepted = shell.run("options.accept", &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{typed:?}");
        assert_eq!(shown, [json!(typed), json!(WRONG_NUMBER_MESSAGE), json!(true)], "{typed:?}");
        assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains(WRONG_NUMBER_MESSAGE)), "{typed:?}: {refused:?}");
        assert_eq!(page_after_refusal, json!("beta.boxes"), "{typed:?}: the window stays open");
        assert_eq!(in_force_after_refusal, (10, TestTone::Soft), "{typed:?}: nothing is saved, not what was right either");
        assert_eq!((corrected, message_afterwards, accepted), (CommandOutcome::Completed, Value::Null, CommandOutcome::Completed), "{typed:?}");
        assert_eq!((shell.level_in_force(&LEVEL), tone_in_force(&shell)), (7, TestTone::Hard), "{typed:?}");
    }
}

/// Covers OPTIONS-054: OK goes to the first page with wrong input wherever the user is, expands what that page is in, and keeps everything that was chosen.
#[test]
fn accept_when_another_page_has_wrong_input_should_go_to_that_page_and_keep_everything() {
    // Arrange
    let shell = OptionsShell::with_boxes().expect("the shell can be set up");
    shell.open_at("beta.boxes");
    shell.set(LEVEL.name, "many");
    shell.run("options.select-page", &[("page", "alpha.general")]);
    shell.choose(&IS_ON, true);
    shell.run("options.collapse-section", &[("section", "beta")]);

    // Act
    let refused = shell.run("options.accept", &[]);

    // Assert
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains(LEVEL_LABEL)), "{refused:?}");
    assert_eq!((shell.window_field("selected"), shell.window_field("page")), (json!("beta.boxes"), json!("beta.boxes")));
    assert_eq!(shell.entry("beta").get("isExpanded"), Some(&json!(true)));
    assert_eq!(shell.control_field(LEVEL.name, "value"), json!("many"));
    assert!(!shell.in_force(&IS_ON), "nothing is saved");
    shell.run("options.select-page", &[("page", "alpha.general")]);
    assert_eq!(shell.shown(&IS_ON), (Some(true), Some(true)), "the other changes wait for the next OK");
}

/// Covers OPTIONS-051 and OPTIONS-054: Cancel closes the window whatever is in its boxes, and nothing of it is there the next time.
#[test]
fn cancel_when_a_number_is_wrong_should_close_the_window_and_drop_the_text() {
    // Arrange
    let shell = OptionsShell::with_boxes().expect("the shell can be set up");
    shell.open_at("beta.boxes");
    shell.set(LEVEL.name, "many");

    // Act
    let cancelled = shell.run("options.cancel", &[]);
    let closed = shell.window_state();
    shell.open_at("beta.boxes");

    // Assert
    assert_eq!((cancelled, closed), (CommandOutcome::Completed, Value::Null));
    let shown = ["value", "message", "isChanged"].map(|field| shell.control_field(LEVEL.name, field));
    assert_eq!(shown, [json!(10), Value::Null, json!(false)]);
    assert_eq!(shell.level_in_force(&LEVEL), 10);
}

/// Covers OPTENV-024, OPTIONS-052 and OPTIONS-083: a list shows the value in force and the name of every value, takes one of them and nothing else, and OK
/// puts it in force.
#[test]
fn set_value_when_a_choice_is_one_of_the_list_should_show_it_and_keep_it_with_ok() {
    // Arrange
    let shell = OptionsShell::with_boxes().expect("the shell can be set up");
    shell.open_at("beta.boxes");
    let read = |field: &str| shell.control_field(TONE.name, field);
    let at_first = ["kind", "value", "isChanged", "isEnabled", "isImplemented", "message"].map(read);
    let choices = read("choices");

    // Act
    let unknown = ["loud", "", "Hard", "true"].map(|value| shell.set(TONE.name, value));
    let after_unknown = [read("value"), read("isChanged")];
    let outcome = shell.set(TONE.name, "very-hard");
    let chosen = [read("value"), read("isChanged")];
    let in_force_before_ok = tone_in_force(&shell);
    let accepted = shell.run("options.accept", &[]);

    // Assert
    assert_eq!(at_first, [json!("choice"), json!("soft"), json!(false), json!(true), json!(true), Value::Null]);
    let named: Vec<Value> = TONES.iter().map(|choice| json!({ "value": choice.value, "name": choice.name })).collect();
    assert_eq!(choices, Value::Array(named));
    assert!(unknown.iter().all(|refused| matches!(refused, CommandOutcome::Failed { message } if !message.is_empty())), "{unknown:?}");
    assert_eq!(after_unknown, [json!("soft"), json!(false)]);
    assert_eq!((outcome, accepted), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(chosen, [json!("very-hard"), json!(true)]);
    assert_eq!((in_force_before_ok, tone_in_force(&shell)), (TestTone::Soft, TestTone::VeryHard));
}

/// Covers OPTIONS-041: a box that depends on a setting that is off cannot be changed, and can as soon as that one is on in the window.
#[test]
fn set_value_when_a_box_depends_on_a_setting_that_is_off_should_refuse_it_until_that_one_is_on() {
    // Arrange
    let shell = OptionsShell::with_boxes().expect("the shell can be set up");
    shell.open_at("beta.boxes");

    // Act
    let refused = shell.set(REACH.name, "9");
    let disabled = ["value", "isEnabled", "isChanged"].map(|field| shell.control_field(REACH.name, field));
    shell.run("options.select-page", &[("page", "beta.last")]);
    shell.choose(&IS_LATE, true);
    shell.run("options.select-page", &[("page", "beta.boxes")]);
    let is_enabled = shell.control_field(REACH.name, "isEnabled");
    let outcome = shell.set(REACH.name, "9");

    // Assert
    assert!(matches!(&refused, CommandOutcome::Failed { message } if !message.is_empty()), "{refused:?}");
    assert_eq!(disabled, [json!(5), json!(false), json!(false)]);
    assert_eq!((is_enabled, outcome), (json!(true), CommandOutcome::Completed));
    assert_eq!(shell.control_field(REACH.name, "value"), json!(9));
}

/// Covers OPTIONS-033 and OPTENV-019: a box whose setting does not exist yet says so, shows no value and names no setting that could be changed.
#[test]
fn open_when_a_page_has_boxes_without_a_setting_should_show_them_as_not_implemented() {
    // Arrange
    let shell = OptionsShell::with_boxes().expect("the shell can be set up");

    // Act
    shell.open_at("beta.boxes");

    // Assert
    let contents = Value::Array(flattened(&shell.window_field("contents")));
    for (label, kind) in [(PLANNED_NUMBER_LABEL, "number"), (PLANNED_CHOICE_LABEL, "choice")] {
        let control = find(&contents, "label", label);
        let shown = ["kind", "setting", "value", "isEnabled", "isImplemented"].map(|field| control.get(field).cloned().unwrap_or_default());
        assert_eq!(shown, [json!(kind), Value::Null, Value::Null, json!(false), json!(false)], "{label}");
    }
}

/// Covers OPTIONS-043: a number or a choice that changes elsewhere while the window is open shows in it, unless the user has changed that one in the window.
#[test]
fn set_when_a_value_changes_elsewhere_should_show_it_unless_the_user_changed_it_in_the_window() {
    // Arrange
    let shell = OptionsShell::with_boxes().expect("the shell can be set up");
    shell.open_at("beta.boxes");
    shell.set(LEVEL.name, "7");

    // Act
    shell.shell.context.update(|app| {
        SettingsRegistry::set(app, &LEVEL, TestLevel(20));
        SettingsRegistry::set(app, &REACH, TestLevel(30));
        SettingsRegistry::set(app, &TONE, TestTone::Hard);
    });
    shell.settle();

    // Assert
    let shown = |name: &str| [shell.control_field(name, "value"), shell.control_field(name, "isChanged")];
    assert_eq!(shown(LEVEL.name), [json!(7), json!(true)], "what the user typed stays");
    assert_eq!((shown(REACH.name), shown(TONE.name)), ([json!(30), json!(false)], [json!("hard"), json!(false)]));
}

/// Covers OPTENV-024 and OPTIONS-071: a control that does not fit the values of its setting is refused with its page, by the setting's name.
#[test]
fn register_options_page_when_a_control_does_not_fit_its_setting_should_refuse_the_page() {
    /// A list that has no name for one of the values.
    const TOO_FEW: &[OptionsChoice] = &[OptionsChoice { value: "soft", name: "Soft" }, OptionsChoice { value: "hard", name: "Hard" }];
    /// A list with a value that the setting does not have.
    const TOO_MANY: &[OptionsChoice] = &[
        OptionsChoice { value: "soft", name: "Soft" },
        OptionsChoice { value: "hard", name: "Hard" },
        OptionsChoice { value: "very-hard", name: "Harder" },
        OptionsChoice { value: "silent", name: "Silent" },
    ];
    let cases = [
        ("a number box for an on/off setting", OptionsSetting::number(&IS_ON, "Level:"), IS_ON.name),
        ("a number box for a setting with a few values", OptionsSetting::number(&TONE, "Level:"), TONE.name),
        ("a list for a number", OptionsSetting::choice(&LEVEL, "Tone:", TONES), LEVEL.name),
        ("a list without a name for a value", OptionsSetting::choice(&TONE, "Tone:", TOO_FEW), TONE.name),
        ("a list with a value that is none of the setting", OptionsSetting::choice(&TONE, "Tone:", TOO_MANY), TONE.name),
        ("a check box for a number", OptionsSetting::check_box_named(LEVEL.name, "Level"), LEVEL.name),
    ];
    for (case, setting, name) in cases {
        // Arrange
        let shell = OptionsShell::with_boxes().expect("the shell can be set up");
        let page = OptionsPage { entry: entry_of("gamma.unfit", "Unfit", Some("gamma"), None), contents: vec![OptionsItem::Setting(setting)] };

        // Act
        let result = shell.shell.context.update(|app| register_options_page(app, page));

        // Assert
        assert_eq!(result, Err(RegistrationError::UnfitControl { name }), "{case}");
        assert!(matches!(shell.open_at("gamma.unfit"), CommandOutcome::Failed { .. }), "{case}: nothing of the page is kept");
    }
}
