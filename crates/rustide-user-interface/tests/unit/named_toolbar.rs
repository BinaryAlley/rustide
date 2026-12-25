//! Unit tests for [`NamedToolbar`].

use std::{cell::Cell, rc::Rc};

use gpui::TestAppContext;
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOutcome};

use crate::{
    CommandDispatcher, NamedToolbar, RegistrationError, ToolbarPresence,
    named_toolbar::{STANDARD_TOOLBAR, register_named_toolbar},
    shown_toolbars::ShownToolbars,
};

/// The command of the toolbar under test.
const COMMAND: CommandId = CommandId::new("test.toolbar");

/// The group of the toolbar under test.
const GROUP: &str = "test.buttons";

/// Returns the toolbar under test, which is there as `presence` says.
fn toolbar(presence: Option<ToolbarPresence>) -> NamedToolbar {
    NamedToolbar { command: Command::new(COMMAND, "Tested"), groups: &[GROUP], presence }
}

/// Covers MENUBAR-054: a toolbar's command shows and hides its groups, and those that no toolbar names go with Standard.
#[test]
fn is_group_shown_when_toolbars_are_hidden_should_go_by_the_toolbar_of_the_group() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| register_named_toolbar(app, toolbar(None))).expect("the command is new");
    let read = || context.read(|app| [GROUP, "test.others"].map(|group| NamedToolbar::is_group_shown(app, group)));
    let at_first = read();

    // Act
    let outcome = context.update(|app| CommandDispatcher::run(COMMAND, &CommandArguments::default(), app));
    let hidden = read();
    context.update(|app| ShownToolbars::toggle(app, STANDARD_TOOLBAR));
    let both_hidden = read();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!([at_first, hidden, both_hidden], [[true, true], [false, true], [false, false]]);
}

/// Covers MENUBAR-054: a toolbar that is not there is not shown, and its command is disabled, changes nothing and says why.
#[test]
fn register_named_toolbar_when_the_toolbar_comes_and_goes_should_let_the_command_run_only_while_it_is_there() {
    // Arrange
    let context = TestAppContext::single();
    let is_there = Rc::new(Cell::new(false));
    let asked = Rc::clone(&is_there);
    let presence: ToolbarPresence = Rc::new(move |_| if asked.get() { Ok(()) } else { Err("Nothing to show.".to_owned()) });
    context.update(|app| register_named_toolbar(app, toolbar(Some(presence)))).expect("the command is new");
    let read = || context.read(|app| (CommandDispatcher::is_enabled(app, COMMAND), NamedToolbar::all(app).iter().any(|registered| registered.is_shown(app))));
    let run = || context.update(|app| CommandDispatcher::run(COMMAND, &CommandArguments::default(), app));

    // Act
    let refused = (run(), read());
    is_there.set(true);
    let before = read();
    let done = (run(), read());

    // Assert
    assert_eq!(refused, (CommandOutcome::Failed { message: "Nothing to show.".to_owned() }, (false, false)));
    assert_eq!(before, (true, true), "the refused command has hidden nothing");
    assert_eq!(done, (CommandOutcome::Completed, (true, false)));
}

#[test]
fn register_named_toolbar_when_the_command_is_taken_should_fail_and_keep_the_first() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| register_named_toolbar(app, toolbar(None))).expect("the command is new");

    // Act
    let again = context.update(|app| register_named_toolbar(app, toolbar(None)));

    // Assert
    assert_eq!(again, Err(RegistrationError::Command(CommandError::DuplicateId { id: COMMAND })));
    assert_eq!(context.read(|app| NamedToolbar::all(app).len()), 1);
}
