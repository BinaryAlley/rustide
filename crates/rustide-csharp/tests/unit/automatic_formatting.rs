//! Unit tests for [`AutomaticFormatting`].

use gpui::TestAppContext;
use rustide_language::FormattingTrigger;
use rustide_user_interface::{RegistrationError, Setting, SettingsRegistry};

use crate::automatic_formatting::{
    AutomaticFormatting, FORMAT_BLOCK_ON_CLOSING_BRACE, FORMAT_ON_PASTE, FORMAT_ON_RETURN, FORMAT_STATEMENT_ON_SEMICOLON, FORMAT_WHEN_TYPING,
    register_automatic_formatting,
};

/// Everything that can format C# code without being asked, and a character that never does.
const TRIGGERS: [FormattingTrigger; 6] = [
    FormattingTrigger::Typed('{'),
    FormattingTrigger::Typed(';'),
    FormattingTrigger::Typed('}'),
    FormattingTrigger::NewLineBetweenBraces,
    FormattingTrigger::Pasted,
    FormattingTrigger::Typed(','),
];

/// Covers FORMAT-010: everything is on by default, each setting switches its own, and the one for typing also those for `;` and `}`.
#[test]
fn formats_after_when_a_setting_is_off_should_leave_out_what_it_is_about() {
    let cases: [(Option<&Setting<bool>>, [bool; 6]); 6] = [
        (None, [true, true, true, true, true, false]),
        (Some(&FORMAT_WHEN_TYPING), [false, false, false, true, true, false]),
        (Some(&FORMAT_STATEMENT_ON_SEMICOLON), [true, false, true, true, true, false]),
        (Some(&FORMAT_BLOCK_ON_CLOSING_BRACE), [true, true, false, true, true, false]),
        (Some(&FORMAT_ON_RETURN), [true, true, true, false, true, false]),
        (Some(&FORMAT_ON_PASTE), [true, true, true, true, false, false]),
    ];
    for (switched_off, expected) in cases {
        // Arrange
        let context = TestAppContext::single();
        let formatting = AutomaticFormatting::default();
        context.update(|app| {
            register_automatic_formatting(app).expect("nothing is registered yet");
            if let Some(setting) = switched_off {
                SettingsRegistry::set(app, setting, false);
            }
        });

        // Act
        context.read(|app| formatting.follow_settings(app));

        // Assert
        assert_eq!(TRIGGERS.map(|trigger| formatting.formats_after(trigger)), expected, "off: {:?}", switched_off.map(|setting| setting.name));
    }
}

#[test]
fn register_automatic_formatting_when_called_again_should_return_the_setting_that_is_there() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register_automatic_formatting).expect("nothing is registered yet");

    // Act
    let again = context.update(register_automatic_formatting);

    // Assert
    assert_eq!(again, Err(RegistrationError::DuplicateSetting { name: FORMAT_WHEN_TYPING.name }));
}
