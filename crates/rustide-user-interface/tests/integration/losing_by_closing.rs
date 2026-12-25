//! Integration tests for closing documents that keep something nowhere else, such as snapshots of memory (MEMPROF-100): the question before it is lost, and
//! what follows its answers.

use gpui::{Entity, TestAppContext};
use rustide_commands::{CommandError, CommandId, CommandOutcome};
use rustide_user_interface::{ANSWER_QUESTION, CLOSE_DOCUMENT, DocumentWell, ExitProgress, OPEN_FILE, StateRegistry, exit_progress};
use serde_json::{Value, json};

use crate::{
    document_well::{CreatedViews, file, run, run_with, shell},
    fake_document_view::FakeDocumentView,
};

/// File > Exit.
const EXIT: CommandId = CommandId::new("file.exit");

/// The question before a document closes.
const BEFORE_CLOSING: &str = "documents.lose-contents";

/// The question before Rustide exits.
const BEFORE_EXIT: &str = "documents.lose-contents-before-exit";

/// Sets up the shell with the document `heap.txt`, which has `changes` that are not saved and keeps two snapshots.
fn shell_with_contents(context: &TestAppContext, changes: bool) -> Result<(Entity<DocumentWell>, CreatedViews), CommandError> {
    let (_solution, documents, created) = shell(context, |_| true)?;
    run(context, OPEN_FILE, Some(&file("heap.txt")));
    change_view(context, &created, |view| {
        view.is_dirty = changes;
        view.loss_on_closing = Some("2 snapshots");
    });
    Ok((documents, created))
}

/// Changes the document by `change`.
fn change_view(context: &TestAppContext, created: &CreatedViews, change: impl FnOnce(&mut FakeDocumentView)) {
    if let Some(view) = created.borrow().first() {
        context.update(|app| view.update(app, |fake, _| change(fake)));
    }
}

/// Returns the open question, or null.
fn question(context: &TestAppContext) -> Value {
    context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Returns the kind of the open question, or null.
fn kind(context: &TestAppContext) -> Value {
    question(context).get("kind").cloned().unwrap_or_default()
}

/// Answers the open question with `answer`.
fn answer(context: &TestAppContext, answer: &str) -> CommandOutcome {
    let number = question(context).get("id").map_or_default(Value::to_string);
    let outcome = run_with(context, ANSWER_QUESTION, &[("question", &number), ("answer", answer)]);
    context.run_until_parked();
    outcome
}

/// Returns how many documents are open, and how far Rustide is with exiting.
fn what_is_open(context: &TestAppContext, documents: &Entity<DocumentWell>) -> (usize, ExitProgress) {
    context.read(|app| (documents.read(app).documents().len(), exit_progress(app)))
}

/// Covers MEMPROF-100: both ways to lose the contents ask first, say what is lost, and keep everything unless told otherwise.
#[test]
fn run_when_a_document_keeps_something_nowhere_else_should_ask_and_cancel_by_default() {
    for (command, expected) in [(CLOSE_DOCUMENT, BEFORE_CLOSING), (EXIT, BEFORE_EXIT)] {
        // Arrange
        let context = TestAppContext::single();
        let (documents, _created) = shell_with_contents(&context, false).expect("the commands are new");

        // Act
        let outcome = run(&context, command, None);
        let asked = question(&context);
        let before = what_is_open(&context, &documents);
        let canceled = answer(&context, "cancel");

        // Assert
        assert!(matches!(outcome, CommandOutcome::Asked { .. }), "{command}: {outcome:?}");
        assert_eq!((asked.get("kind"), asked.get("isUserOnly")), (Some(&json!(expected)), Some(&json!(true))), "{command}: {asked}");
        assert_eq!((asked.pointer("/items/0/text"), asked.pointer("/items/0/detail")), (Some(&json!("heap.txt")), Some(&json!("2 snapshots"))), "{asked}");
        let is_default = asked.pointer("/answers/1/isDefault").zip(asked.pointer("/answers/1/id"));
        assert_eq!(is_default, Some((&json!(true), &json!("cancel"))), "{command}: {asked}");
        assert_eq!((canceled, kind(&context)), (CommandOutcome::Completed, Value::Null), "{command}");
        assert_eq!([before, what_is_open(&context, &documents)], [(1, ExitProgress::Running); 2], "{command}: nothing closes");
    }
}

/// Covers MEMPROF-100: the other answer goes on.
#[test]
fn answer_question_when_the_contents_are_given_up_should_go_on() {
    for command in [CLOSE_DOCUMENT, EXIT] {
        // Arrange
        let context = TestAppContext::single();
        let (documents, _created) = shell_with_contents(&context, false).expect("the commands are new");
        run(&context, command, None);

        // Act
        let outcome = answer(&context, "close");

        // Assert
        let expected = if command == EXIT { (1, ExitProgress::Ended) } else { (0, ExitProgress::Running) };
        assert_eq!((outcome, what_is_open(&context, &documents)), (CommandOutcome::Completed, expected), "{command}");
    }
}

/// Covers MEMPROF-100 with EDITOR-121: unsaved changes are asked about first, and giving them up does not give up the rest.
#[test]
fn answer_question_when_unsaved_changes_are_given_up_should_ask_about_the_rest_next() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = shell_with_contents(&context, true).expect("the commands are new");

    // Act
    run(&context, CLOSE_DOCUMENT, None);
    let first = kind(&context);
    answer(&context, "dont-save");
    let (second, open) = (kind(&context), what_is_open(&context, &documents).0);
    answer(&context, "close");

    // Assert
    assert_eq!((first, second, open), (json!("documents.save-changes"), json!(BEFORE_CLOSING), 1));
    assert_eq!((kind(&context), what_is_open(&context, &documents).0), (Value::Null, 0));
}

/// Covers MEMPROF-100 with QUESTION-022: when something else would be lost by now, the question comes again; when nothing would be, it does not.
#[test]
fn answer_question_when_the_contents_have_changed_meanwhile_should_look_again() {
    for (now, expected) in [(Some("3 snapshots"), (json!(BEFORE_CLOSING), 1)), (None, (Value::Null, 0))] {
        // Arrange
        let context = TestAppContext::single();
        let (documents, created) = shell_with_contents(&context, false).expect("the commands are new");
        run(&context, CLOSE_DOCUMENT, None);
        change_view(&context, &created, |view| view.loss_on_closing = now);

        // Act
        answer(&context, "close");

        // Assert
        assert_eq!((kind(&context), what_is_open(&context, &documents).0), expected, "{now:?}");
    }
}
