//! Integration tests for questions whose dialog has a look of its own (QUESTION-072): its size, its check box and the button that copies the list.

use std::rc::Rc;

use gpui::{App, Global, Modifiers, TestAppContext, VisualTestContext, px, size};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{
    COPY_QUESTION, CommandDispatcher, DELETE_FILES, PreparedQuestion, Question, QuestionCheckBox, QuestionId, QuestionItem, QuestionLook, QuestionService,
};

use crate::{
    asked_questions::{AskedQuestions, SAVE, is_question_open, many_items, question_of, question_state},
    question_dialog::{QuestionShell, bounds_of, button, dialog_size, press},
};

/// The command behind the check box of the tests.
const TOGGLE: CommandId = CommandId::new("test.toggle");

/// The look of the questions of the tests, which is that of no feature.
const LOOK: QuestionLook = QuestionLook {
    size: |_| size(px(500.0), px(400.0)),
    can_copy: true,
    check_box: Some(QuestionCheckBox { label: "Don't show this again", command: TOGGLE, is_checked }),
};

/// What the check box stands for.
struct Switch(bool);

impl Global for Switch {}

/// Returns whether the switch is on.
fn is_checked(app: &App) -> bool {
    app.try_global::<Switch>().is_some_and(|switch| switch.0)
}

/// Registers the command behind the check box.
#[expect(clippy::expect_used, reason = "a command that cannot be registered must fail the test that needs it")]
fn register_switch(context: &TestAppContext) {
    let toggle = Rc::new(|_: &CommandArguments, app: &mut App| {
        let is_on = is_checked(app);
        app.set_global(Switch(!is_on));
        Ok(())
    });
    context.update(|app| CommandDispatcher::register(app, Command::new(TOGGLE, "Toggle"), Some(toggle))).expect("the command is new");
}

/// Asks a question with `items` and `look`.
#[expect(clippy::expect_used, reason = "a question that cannot be asked must fail the test about it")]
fn ask(context: &TestAppContext, items: Vec<QuestionItem>, look: QuestionLook) -> QuestionId {
    let prepared = PreparedQuestion::new(Question { items, ..question_of(&SAVE) }, |_, _| {}).with_look(look);
    context.update(|app| QuestionService::ask_prepared(app, prepared)).expect("no question is open")
}

/// Asks a question with two items and the look of the tests in `shell`, and returns its window.
#[expect(clippy::expect_used, reason = "a dialog that does not open must fail the test that looks at it")]
fn open(shell: &QuestionShell) -> VisualTestContext {
    register_switch(shell.context());
    let before = shell.context().windows();
    ask(shell.context(), many_items(2), LOOK);
    shell.context().run_until_parked();
    shell.window_besides(&before).expect("the dialog opens in one window of its own")
}

/// Covers QUESTION-072: the dialog is as large as the feature says, and the list takes what the rest leaves.
#[test]
fn ask_prepared_when_the_question_has_a_look_should_give_the_dialog_its_size_and_the_list_the_rest() {
    // Arrange
    let shell = QuestionShell::new().expect("the shell can be set up");

    // Act
    let mut dialog = open(&shell);

    // Assert
    let metrics = Theme::dark().metrics;
    assert_eq!(dialog_size(&mut dialog), (500.0, 400.0));
    let [list, copy, check_box] = ["question-list", "question-copy", "question-check-box"].map(|selector| bounds_of(&mut dialog, selector).expect(selector));
    let [save, cancel] = ["save", "cancel"].map(|answer| button(&mut dialog, answer).expect("the button is drawn"));
    assert!(f32::from(list.size.height) > metrics.question_list_height.get(), "the list is as high as in other dialogs: {list:?}");
    assert!(copy.bottom() <= list.top() && (copy.right() - list.right()).abs() < px(1.0), "{copy:?}, {list:?}");
    assert!(check_box.left() < save.left() && check_box.right() <= save.left() && check_box.top() >= list.bottom(), "{check_box:?}, {save:?}");
    assert_eq!(
        (f32::from(save.size.width), f32::from(cancel.size.width)),
        (metrics.question_wide_button_width.get(), metrics.question_wide_button_width.get())
    );
}

/// Covers QUESTION-072: the check box runs its command at once, by a click and by Space, and the question stays open.
#[test]
fn check_box_when_it_is_pressed_should_run_its_command_and_leave_the_question_open() {
    // Arrange
    let shell = QuestionShell::new().expect("the shell can be set up");
    let mut dialog = open(&shell);
    let place = bounds_of(&mut dialog, "question-check-box").expect("the check box is drawn").center();
    let is_ticked = || question_state(shell.context())["checkBox"]["isChecked"].clone();
    let before = is_ticked();

    // Act
    dialog.simulate_click(place, Modifiers::none());
    let after_click = is_ticked();
    // The focus is on the first of three buttons; the check box follows the last one.
    for _ in 0..3 {
        press(&mut dialog, "tab", false);
    }
    press(&mut dialog, "space", false);
    let after_space = is_ticked();

    // Assert
    assert_eq!([before, after_click, after_space], [false, true, false]);
    assert!(is_question_open(shell.context()), "the check box has answered the question");
}

/// Covers QUESTION-072: the whole list is copied, a line for each item.
#[test]
fn copy_question_when_the_look_has_the_button_should_copy_every_item() {
    // Arrange
    let context = TestAppContext::single();
    AskedQuestions::register(&context).expect("nothing is registered yet");
    let items = vec![QuestionItem::new("Shop").large(), QuestionItem::new("Updates:").bold(), QuestionItem::new("River").with_detail("MIT")];
    let id = ask(&context, items, LOOK);

    // Act
    let outcome = context.update(|app| CommandDispatcher::run(COPY_QUESTION, &CommandArguments::default().with("question", id.to_string()), app));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(context.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("Shop\nUpdates:\nRiver MIT"));
}

/// Covers QUESTION-072: an agent copies no more than it may read.
#[test]
fn copy_question_when_an_agent_may_not_read_an_item_should_copy_what_it_reads_instead() {
    // Arrange
    let context = TestAppContext::single();
    AskedQuestions::register(&context).expect("nothing is registered yet");
    let items = vec![QuestionItem::new("secret.txt").with_detail("C:/private").guarded(Some(&DELETE_FILES), "A file"), QuestionItem::new("open")];
    let arguments = CommandArguments::default().with("question", ask(&context, items, LOOK).to_string());

    // Act
    let outcome = context
        .update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |origin_app| CommandDispatcher::run(COPY_QUESTION, &arguments, origin_app)));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(context.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("A file\nopen"));
}

/// Covers QUESTION-072: a question without such a look has no check box, and its list is not copied; neither is that of a question which is not open.
#[test]
fn copy_question_when_there_is_nothing_to_copy_should_fail() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let id = context.update(|app| asked.ask("it", question_of(&SAVE), app)).expect("no question is open");

    for question in [id.to_string(), "999".to_owned(), String::new()] {
        // Act
        let outcome = context.update(|app| CommandDispatcher::run(COPY_QUESTION, &CommandArguments::default().with("question", question.clone()), app));

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{question}: {outcome:?}");
    }
    assert!(question_state(&context).get("checkBox").is_none());
}
