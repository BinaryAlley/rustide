//! Unit tests for the parts of [`QuestionDialog`] that do not need the shell: its title bar and the theme.

use std::{cell::RefCell, rc::Rc};

use gpui::{Modifiers, TestAppContext, VisualTestContext};
use rustide_commands::CommandOrigin;
use rustide_theme::{LogicalPixels, Theme};

use crate::{
    ActiveTheme, Question, QuestionAnswer, QuestionKind, QuestionService, asked_question::AskedQuestion, question_dialog::QuestionDialog,
    register_question_commands,
};

/// The kind of the question of these tests.
const KIND: QuestionKind = QuestionKind {
    id: "test.kind",
    description: "Asks whether to go on.",
    answers: &[
        QuestionAnswer { id: "go-on", permissions: &[], is_default: true, is_way_out: false },
        QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true },
    ],
    user_only: None,
};

/// Asks a question in `context` and returns it, with the answers it gets.
fn ask(context: &TestAppContext) -> (Rc<AskedQuestion>, Rc<RefCell<Vec<&'static str>>>) {
    let answers: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    let given = Rc::clone(&answers);
    let question = Question {
        kind: KIND.id,
        origin: CommandOrigin::User,
        title: "Go On".into(),
        text: "Go on?".into(),
        items: Vec::new(),
        note: None,
        labels: vec![("go-on", "Go On".into()), ("cancel", "Cancel".into())],
    };
    let open = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        register_question_commands(app).expect("the ids are new");
        QuestionService::register(app, KIND).expect("the kind is valid");
        QuestionService::ask(app, question, move |answer, _| given.borrow_mut().push(answer)).expect("no question is open");
        QuestionService::open(app)
    });
    (open.expect("the question is open"), answers)
}

/// Covers QUESTION-021: the close button in the title bar gives the way out.
#[test]
fn render_when_the_close_button_is_clicked_should_give_the_way_out() {
    // Arrange
    let mut context = TestAppContext::single();
    let (question, answers) = ask(&context);
    let (_view, dialog): (_, &mut VisualTestContext) = context.add_window_view(|window, view_context| QuestionDialog::new(question, window, view_context));
    dialog.run_until_parked();
    let button = dialog.debug_bounds("dialog-close").expect("the close button is drawn");

    // Act
    dialog.simulate_click(button.center(), Modifiers::none());
    dialog.run_until_parked();

    // Assert
    assert_eq!(*answers.borrow(), ["cancel"]);
}

/// Covers QUESTION-016: the dialog is drawn with the theme's tokens, and again when the theme changes while it is open.
#[test]
fn render_when_the_theme_changes_should_follow_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let (question, _answers) = ask(&context);
    let (_view, dialog): (_, &mut VisualTestContext) = context.add_window_view(|window, view_context| QuestionDialog::new(question, window, view_context));
    dialog.run_until_parked();
    let before = dialog.debug_bounds("dialog-button-Cancel").expect("the button is drawn");
    let mut theme = Theme::dark();
    theme.metrics.dialog_button_height = LogicalPixels::new(2.0 * theme.metrics.dialog_button_height.get());

    // Act
    dialog.update(|_, app| app.set_global(ActiveTheme(theme)));
    dialog.run_until_parked();

    // Assert
    let after = dialog.debug_bounds("dialog-button-Cancel").expect("the button is drawn");
    assert!(after.size.height > before.size.height, "{after:?} after {before:?}");
}
