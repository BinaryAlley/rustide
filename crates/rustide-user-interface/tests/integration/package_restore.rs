//! Integration tests for what features share that change which packages the solution needs (specs/packages/restore-on-open.md, RESTORE-045).

use std::{cell::Cell, rc::Rc};

use gpui::{App, TestAppContext};
use rustide_commands::{Command, CommandOrigin};
use rustide_user_interface::{
    CommandDispatcher, RESTORE_PACKAGES, restore_packages, restore_packages_after_change, set_restore_reminder, with_restore_refusal,
};
use serde_json::json;

/// An agent.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// Covers RESTORE-045: whoever is behind the change, the feature gets the reason of a refusal, and only a person is told it. After a restore that has started
/// there is nothing to tell.
#[test]
fn restore_packages_after_change_when_refused_should_return_why_and_tell_only_a_person() {
    let cases = [
        (CommandOrigin::User, Err("It is switched off."), Some("It is switched off.")),
        (CommandOrigin::Agent(None), Err("It is switched off."), None),
        (CommandOrigin::Rustide, Err("It is switched off."), None),
        (CommandOrigin::User, Ok(()), None),
    ];
    for (origin, answer, expected) in cases {
        // Arrange
        let context = TestAppContext::single();
        let restore = Rc::new(move |_: &_, _: &mut _| answer.map_err(str::to_owned));
        context.update(|app| CommandDispatcher::register(app, Command::new(RESTORE_PACKAGES, "Restore"), Some(restore))).expect("the id is new");
        let mut told = None;

        // Act
        let refusal = context.update(|app| {
            CommandDispatcher::run_for(app, origin, |origin_app| restore_packages_after_change(origin_app, |reason, _| told = Some(reason.to_owned())))
        });

        // Assert
        assert_eq!(refusal.as_deref(), answer.err(), "{origin:?}");
        assert_eq!(told.as_deref(), expected, "{origin:?}");
    }
}

/// Covers RESTORE-045: the state of a change has the reason only when there is one.
#[test]
fn with_restore_refusal_when_there_is_a_reason_should_add_it() {
    // Arrange
    let state = json!({ "number": 1 });

    // Act
    let states = [None, Some("It is switched off.")].map(|refusal| with_restore_refusal(state.clone(), refusal));

    // Assert
    assert_eq!(states, [json!({ "number": 1 }), json!({ "number": 1, "restoreRefusal": "It is switched off." })]);
}

/// Covers RESTORE-045: only a call that the command refuses is handed to what remembers it, for whoever has asked, and one that it remembers is no refusal.
#[test]
fn restore_packages_when_the_command_refuses_should_ask_whether_the_call_is_remembered() {
    let busy = || Err("One is running.".to_owned());
    for (answer, is_remembered, expected, expected_asked) in
        [(Ok(()), true, Ok(()), None), (busy(), true, Ok(()), Some(AGENT)), (busy(), false, busy(), Some(AGENT))]
    {
        // Arrange
        let context = TestAppContext::single();
        let asked = Rc::new(Cell::new(None));
        let noted = Rc::clone(&asked);
        let restore = Rc::new(move |_: &_, _: &mut _| answer.clone());
        let register = |app: &mut App| CommandDispatcher::register(app, Command::new(RESTORE_PACKAGES, "Restore"), Some(restore));
        context.update(register).expect("the id is new");
        let reminder = Rc::new(move |app: &mut App| {
            noted.set(Some(CommandDispatcher::origin(app)));
            is_remembered
        });
        context.update(|app| set_restore_reminder(app, reminder));

        // Act
        let result = context.update(|app| CommandDispatcher::run_for(app, AGENT, restore_packages));

        // Assert
        assert_eq!((result, asked.get()), (expected, expected_asked));
    }
}
