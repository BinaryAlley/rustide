//! Integration tests for the dialog of a question whose feature refuses an answer: it stays until an answer is carried out (QUESTION-070), in headless windows.

use std::{cell::Cell, rc::Rc};

use gpui::{Modifiers, TestAppContext, VisualTestContext};
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_user_interface::Question;

use crate::{
    asked_questions::{AskedQuestions, SAVE, question_of, question_state},
    checked_question::{CheckedQuestion, REASON, refuse_agents, refuse_all, refused},
    file_command_shell::FileCommandShell,
};

/// The button of the answer `save`.
const SAVE_BUTTON: &str = "dialog-button-SAVE";

/// An agent that answers.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(1)));

/// The shell with its main window, and a question with a check in its dialog.
struct CheckedDialog {
    /// The shell.
    shell: FileCommandShell,
    /// The main window.
    _window: VisualTestContext,
    /// The question.
    checked: CheckedQuestion,
    /// The dialog's window.
    dialog: VisualTestContext,
}

impl CheckedDialog {
    /// Sets up the shell and asks the user a question of the kind [`SAVE`] whose feature checks answers with `check`.
    ///
    /// # Errors
    ///
    /// Returns why there is no dialog.
    fn open(check: impl Fn(&'static str, &mut gpui::App) -> Result<(), String> + 'static) -> Result<Self, String> {
        let mut shell = FileCommandShell::new()?;
        let window = shell.open_window();
        AskedQuestions::with_kinds(&shell.context).map_err(|error| error.to_string())?;
        let before = shell.context.windows();
        let question = Question { origin: CommandOrigin::User, ..question_of(&SAVE) };
        let checked = CheckedQuestion::ask(&shell.context, question, check).map_err(|error| error.to_string())?;
        shell.context.run_until_parked();
        let opened = shell.context.windows().into_iter().find(|handle| !before.contains(handle)).ok_or("no dialog opened")?;
        let dialog = VisualTestContext::from_window(opened, &shell.context);
        dialog.run_until_parked();
        Ok(Self { shell, _window: window, checked, dialog })
    }

    /// Returns the app.
    const fn context(&self) -> &TestAppContext {
        &self.shell.context
    }

    /// Clicks the button of the answer `save`, and returns whether it was drawn.
    fn click_save(&mut self) -> bool {
        let Some(button) = self.dialog.debug_bounds(SAVE_BUTTON) else { return false };
        self.dialog.simulate_click(button.center(), Modifiers::none());
        self.context().run_until_parked();
        true
    }

    /// Presses `key` in the dialog.
    fn press(&mut self, key: &str) {
        self.dialog.simulate_keystrokes(key);
        self.context().run_until_parked();
    }

    /// Returns how many windows are open: the main window, and the dialog while it is there.
    fn window_count(&self) -> usize {
        self.context().windows().len()
    }
}

/// Covers QUESTION-070 and QUESTION-061: the button runs the same command, so the dialog of a refused answer stays, and works again as soon as the feature
/// allows the answer.
#[test]
fn simulate_click_when_the_feature_refuses_the_answer_should_keep_the_dialog_until_it_is_allowed() {
    for has_mouse in [true, false] {
        // Arrange
        let is_refusing = Rc::new(Cell::new(true));
        let refuses = Rc::clone(&is_refusing);
        let mut dialog =
            CheckedDialog::open(move |_, _| if refuses.get() { Err(REASON.to_owned()) } else { Ok(()) }).expect("the dialog opens in a window of its own");
        let before = question_state(dialog.context());
        let give_save = |shown: &mut CheckedDialog| {
            if has_mouse {
                assert!(shown.click_save(), "the button is drawn");
            } else {
                shown.press("enter");
            }
        };

        // Act
        give_save(&mut dialog);

        // Assert
        assert_eq!(dialog.checked.checks(), [("save", CommandOrigin::User)], "with the mouse: {has_mouse}");
        assert_eq!(dialog.checked.answers(), [], "with the mouse: {has_mouse}");
        assert_eq!((dialog.window_count(), question_state(dialog.context())), (2, before), "with the mouse: {has_mouse}: the dialog stays");
        is_refusing.set(false);
        give_save(&mut dialog);
        assert_eq!(dialog.checked.answers(), [("save", CommandOrigin::User)], "with the mouse: {has_mouse}");
        assert_eq!(dialog.window_count(), 1, "with the mouse: {has_mouse}: the dialog closed");
    }
}

/// Covers QUESTION-070: an agent's refused answer leaves the person's dialog there, and the person can give that answer with its button.
#[test]
fn simulate_click_when_an_agent_was_refused_the_same_answer_should_carry_it_out_and_close_the_dialog() {
    // Arrange
    let mut dialog = CheckedDialog::open(refuse_agents).expect("the dialog opens in a window of its own");
    let by_the_agent = dialog.checked.give(dialog.context(), AGENT, "save");
    assert_eq!((by_the_agent, dialog.window_count()), (refused(), 2), "the dialog stays after the refusal");

    // Act
    let was_drawn = dialog.click_save();

    // Assert
    assert!(was_drawn, "the button is still drawn");
    assert_eq!(dialog.checked.answers(), [("save", CommandOrigin::User)]);
    assert_eq!(dialog.window_count(), 1, "the dialog closed");
}

/// Covers QUESTION-070 and QUESTION-021: Esc gives the way out also after a refusal, whatever the feature refuses.
#[test]
fn simulate_keystrokes_when_escape_follows_a_refusal_should_close_the_dialog_with_the_way_out() {
    // Arrange
    let mut dialog = CheckedDialog::open(refuse_all).expect("the dialog opens in a window of its own");
    let was_drawn = dialog.click_save();
    assert_eq!((was_drawn, dialog.window_count()), (true, 2), "the dialog stays after the refusal");

    // Act
    dialog.press("escape");

    // Assert
    assert_eq!(dialog.checked.checks(), [("save", CommandOrigin::User)], "the way out is not checked");
    assert_eq!(dialog.checked.answers(), [("cancel", CommandOrigin::User)]);
    assert_eq!(dialog.window_count(), 1, "the dialog closed");
}
