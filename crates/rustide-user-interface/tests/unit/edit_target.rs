//! Unit tests for [`EditTarget`].

use gpui::{AppContext as _, Hsla, TestAppContext, px};
use rustide_commands::CommandOrigin;

use crate::{CommandDispatcher, EditTarget, TextField, TextFieldStyle, text_field_in_use::TextFieldInUse};

/// The style the tests create fields in.
const STYLE: TextFieldStyle =
    TextFieldStyle { caret: Hsla { h: 0.0, s: 0.0, l: 1.0, a: 1.0 }, caret_width: px(1.0), selection: Hsla { h: 0.6, s: 0.5, l: 0.3, a: 1.0 } };

/// Whether the text field in use is for the user only, on whose behalf a command runs, and whether the command then acts on the field.
const CASES: [(&str, bool, CommandOrigin, bool); 6] = [
    ("an ordinary field and the user", false, CommandOrigin::User, true),
    ("an ordinary field and Rustide", false, CommandOrigin::Rustide, true),
    ("an ordinary field and an agent", false, CommandOrigin::Agent(None), true),
    ("a field for the user only and the user", true, CommandOrigin::User, true),
    ("a field for the user only and Rustide", true, CommandOrigin::Rustide, true),
    ("a field for the user only and an agent", true, CommandOrigin::Agent(None), false),
];

/// Covers MENUBAR-030 and OPTIONS-082: with no document open, an agent's command finds nothing to act on while the user works in a field that is theirs alone.
#[test]
fn current_when_a_text_field_is_in_use_should_be_the_field_unless_it_is_for_the_user_only_and_an_agent_asks() {
    for (case, is_for_user_only, origin, is_the_field) in CASES {
        // Arrange
        let context = TestAppContext::single();
        let field = context.update(|app| {
            let field = app.new(|field_context| {
                let ordinary = TextField::new("7", STYLE, field_context);
                if is_for_user_only { ordinary.for_user_only() } else { ordinary }
            });
            TextFieldInUse::enter(app, field.downgrade());
            field
        });

        // Act
        let target = context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| EditTarget::current(origin_app)));

        // Assert
        let found_the_field = matches!(&target, Some(EditTarget::TextField(found)) if *found == field);
        assert_eq!((found_the_field, target.is_some()), (is_the_field, is_the_field), "case: {case}");
    }
}

/// Covers UNDOREDO-010 and OPTIONS-082: with no document open, an agent's Undo finds no history while the user works in a field that is theirs alone.
#[test]
fn with_history_when_a_text_field_is_in_use_should_be_the_field_unless_it_is_for_the_user_only_and_an_agent_asks() {
    for (case, is_for_user_only, origin, is_the_field) in CASES {
        // Arrange
        let context = TestAppContext::single();
        let field = context.update(|app| {
            let field = app.new(|field_context| {
                let ordinary = TextField::new("7", STYLE, field_context);
                if is_for_user_only { ordinary.for_user_only() } else { ordinary }
            });
            TextFieldInUse::enter(app, field.downgrade());
            field
        });

        // Act
        let target = context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| EditTarget::with_history(origin_app)));

        // Assert
        let found_the_field = matches!(&target, Some(EditTarget::TextField(found)) if *found == field);
        assert_eq!((found_the_field, target.is_some()), (is_the_field, is_the_field), "case: {case}");
    }
}
