//! Integration tests for the quiet moment that a question waits for: what keeps it away that the user cannot see, and what does not (QUESTION-040,
//! QUESTION-069).

use std::time::Duration;

use gpui::{Modifiers, MouseButton, VisualTestContext, point, px};
use rustide_commands::CommandOrigin;
use rustide_user_interface::{CommandDispatcher, PreparedQuestion, Question, QuestionError, QuestionService};

use crate::{
    asked_questions::{AskedQuestions, DELETE, SAVE, is_question_open, question_of},
    file_command_shell::FileCommandShell,
};

/// Much longer than the user must have pressed nothing.
const LONG: Duration = Duration::from_secs(60);

/// Opens the main window of `shell` and makes it the active one.
fn open_active_window(shell: &mut FileCommandShell) -> VisualTestContext {
    let mut window = shell.open_window();
    window.update(|main, _| main.activate_window());
    window.run_until_parked();
    window
}

/// Lets a long time pass in which the user does nothing.
fn pass(shell: &FileCommandShell) {
    shell.context.executor().advance_clock(LONG);
    shell.context.run_until_parked();
}

/// Covers QUESTION-040: the release of a button over another program is not reported, but the next move of the mouse tells that nothing is held.
#[test]
fn ask_when_quiet_when_a_button_was_let_go_elsewhere_should_ask_after_the_next_move() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut window = open_active_window(&mut shell);
    AskedQuestions::with_kinds(&shell.context).expect("the kinds are new");
    let place = window.update(|main, _| point(main.viewport_size().width / 2.0, main.viewport_size().height - px(2.0)));
    window.simulate_mouse_down(place, MouseButton::Left, Modifiers::none());
    let prepare = |_: &mut _| Some(PreparedQuestion::new(Question { origin: CommandOrigin::Rustide, ..question_of(&DELETE) }, |_, _| {}));
    shell.context.update(|app| QuestionService::ask_when_quiet(app, DELETE.id, prepare)).expect("the kind is registered");
    pass(&shell);
    let is_open_while_held = is_question_open(&shell.context);

    // Act
    window.simulate_mouse_move(place, None, Modifiers::none());
    pass(&shell);

    // Assert
    assert_eq!((is_open_while_held, is_question_open(&shell.context)), (false, true));
}

/// Covers QUESTION-069: another command of an agent is refused without a window for the user, who has not done anything.
#[test]
fn check_can_ask_when_an_agent_runs_into_its_own_question_should_go_on_waiting() {
    for (origin, is_shown) in [(CommandOrigin::Agent(None), false), (CommandOrigin::User, true)] {
        // Arrange
        let mut shell = FileCommandShell::new().expect("the shell can be set up");
        let window = open_active_window(&mut shell);
        let asked = AskedQuestions::with_kinds(&shell.context).expect("the kinds are new");
        let before = shell.context.windows().len();
        let question = Question { origin: CommandOrigin::Agent(None), ..question_of(&SAVE) };
        shell.context.update(|app| asked.ask("the first", question, app)).expect("no question is open");
        window.run_until_parked();

        // Act
        let checked = shell.context.update(|app| CommandDispatcher::run_for(app, origin, QuestionService::check_can_ask));
        window.run_until_parked();

        // Assert
        assert!(matches!(checked, Err(QuestionError::AlreadyOpen { .. })), "{origin:?}: {checked:?}");
        assert_eq!(shell.context.windows().len() > before, is_shown, "{origin:?}");
    }
}
