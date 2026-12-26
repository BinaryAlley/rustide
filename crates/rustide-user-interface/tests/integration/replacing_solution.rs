//! Integration tests for [`SolutionReplacement`]: what is asked before a new solution is made, and that nothing is lost until it opens
//! (specs/shell/new-project.md, NEWPROJ-094 and NEWPROJ-098; specs/shell/recent-solutions.md, RECENTSLN-009 and RECENTSLN-012).

use std::{cell::RefCell, fs, rc::Rc};

use gpui::{AsyncApp, Task};
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    OPEN_SOLUTIONS, SaveProblem, SolutionReplacement,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use serde_json::Value;

use crate::closing_solution::{AGENT, LOSE_CONTENTS, SAVE_CHANGES, SAVE_OVER_CHANGES, Solutions, answer_with, number, tabs};

/// A replacement whose steps the test takes one after the other.
struct Replacing {
    /// The shell with the solution "One" open.
    solutions: Solutions,
    /// The replacement, unless a step goes on.
    replacement: Rc<RefCell<Option<SolutionReplacement>>>,
}

/// How a step ended, or `None` while it goes on.
type Ended = Rc<RefCell<Option<Result<(), SaveProblem>>>>;

impl Replacing {
    /// Begins to replace the solution "One" by one in the folder of "Two", on behalf of `origin`.
    ///
    /// # Errors
    ///
    /// Returns why the solutions could not be written.
    fn new(origin: CommandOrigin) -> Result<Self, String> {
        let solutions = Solutions::new()?;
        let replacement = SolutionReplacement::new(&solutions.shell.solution, solutions.folder.path().join("Two"), origin);
        Ok(Self { solutions, replacement: Rc::new(RefCell::new(Some(replacement))) })
    }

    /// Takes the first step, or the second one when `is_opening` says so, and lets it go on as far as it can. Dropping the task gives the step up.
    fn step(&self, is_opening: bool) -> (Task<()>, Ended) {
        let ended = Ended::default();
        let (told, kept, path) = (Rc::clone(&ended), Rc::clone(&self.replacement), self.solutions.path("Two"));
        let task = self.solutions.shell.context.update(|app| {
            app.spawn(async move |task_app: &mut AsyncApp| {
                let Some(mut replacement) = kept.take() else { return };
                let outcome = if is_opening { replacement.open(path, task_app).await } else { replacement.ask_about_unsaved(task_app).await };
                *kept.borrow_mut() = Some(replacement);
                *told.borrow_mut() = Some(outcome);
            })
        });
        self.solutions.shell.context.run_until_parked();
        (task, ended)
    }

    /// Returns the kind of the open question, or nothing when none is open.
    fn question(&self) -> String {
        self.solutions.shell.state("shell.question").get("kind").and_then(Value::as_str).unwrap_or_default().to_owned()
    }

    /// Returns on whose behalf things go on.
    fn origin(&self) -> Option<CommandOrigin> {
        self.replacement.borrow().as_ref().map(SolutionReplacement::origin)
    }

    /// Returns the name of the open solution, and the names of the open documents.
    fn open(&self) -> (Option<String>, Vec<String>) {
        (self.solutions.open_name(), tabs(&self.solutions.shell))
    }
}

/// Covers NEWPROJ-094: each answer to the first question leaves everything open. "Don't Save" gives the changes up only when the new solution opens, and then
/// nobody is asked about them again.
#[test]
fn ask_about_unsaved_when_answered_should_close_nothing_before_the_new_solution_opens() {
    for (answer, is_going_on, save_count) in [("cancel", false, 0), ("save", true, 1), ("dont-save", true, 0)] {
        // Arrange
        let replacing = Replacing::new(CommandOrigin::User).expect("the solutions can be written");
        let document = replacing.solutions.open_document("One/a.txt");
        replacing.solutions.shell.change(&document);

        // Act
        let (_asking, asked) = replacing.step(false);
        let kind = replacing.question();
        answer_with(&replacing.solutions.shell, answer);
        let (after_the_answer, changes) = (replacing.open(), replacing.solutions.shell.changes_and_saves(&document));
        let is_answered = asked.borrow().as_ref().map(Result::is_ok);

        // Assert
        assert_eq!((kind.as_str(), is_answered), (SAVE_CHANGES, Some(is_going_on)), "case: {answer}");
        assert_eq!(after_the_answer, (Some("One".to_owned()), vec!["a.txt".to_owned()]), "case: {answer}");
        assert_eq!(changes, Some((answer != "save", save_count)), "case: {answer}");
        if is_going_on {
            let (_opening, opened) = replacing.step(true);
            replacing.solutions.wait_for("Two");
            assert_eq!((opened.take(), replacing.question()), (Some(Ok(())), String::new()), "case: {answer}");
            assert_eq!(replacing.open(), (Some("Two".to_owned()), Vec::new()), "case: {answer}");
        } else {
            assert!(matches!(asked.take(), Some(Err(SaveProblem::Cancelled(_)))), "case: {answer}");
        }
    }
}

/// Covers NEWPROJ-094: what was changed after the answer is asked about again before anything closes, and Cancel leaves everything as it is.
#[test]
fn open_when_something_was_changed_since_the_answer_should_ask_again() {
    // Arrange
    let replacing = Replacing::new(CommandOrigin::User).expect("the solutions can be written");
    let [first, second] = ["One/a.txt", "One/b.txt"].map(|name| replacing.solutions.open_document(name));
    replacing.solutions.shell.change(&first);
    let (_asking, asked) = replacing.step(false);
    answer_with(&replacing.solutions.shell, "dont-save");
    replacing.solutions.shell.change(&second);

    // Act
    let (_opening, opened) = replacing.step(true);
    let state = replacing.solutions.shell.state("shell.question").to_string();
    answer_with(&replacing.solutions.shell, "cancel");

    // Assert
    assert_eq!(asked.take(), Some(Ok(())));
    assert!(state.contains("b.txt") && !state.contains("a.txt"), "only what is new is asked about: {state}");
    assert!(matches!(opened.take(), Some(Err(SaveProblem::Cancelled(_)))));
    assert_eq!(replacing.open().0.as_deref(), Some("One"));
    assert_eq!([&first, &second].map(|path| replacing.solutions.shell.changes_and_saves(path)), [Some((true, 0)); 2]);
}

/// Covers NEWPROJ-094 with MEMPROF-100: what a document keeps nowhere else is asked about once the new solution is there, and not before.
#[test]
fn open_when_a_document_keeps_something_nowhere_else_should_ask_about_that() {
    for (answer, name) in [("cancel", "One"), ("close", "Two")] {
        // Arrange
        let replacing = Replacing::new(CommandOrigin::User).expect("the solutions can be written");
        replacing.solutions.open_view("heap", |view| (view.is_file, view.loss_on_closing) = (true, Some("2 snapshots")));
        let (_asking, asked) = replacing.step(false);
        let before = replacing.question();

        // Act
        let (_opening, opened) = replacing.step(true);
        let kind = replacing.question();
        answer_with(&replacing.solutions.shell, answer);
        if name == "Two" {
            replacing.solutions.wait_for(name);
        }

        // Assert
        assert_eq!((asked.take(), before.as_str(), kind.as_str()), (Some(Ok(())), "", LOSE_CONTENTS), "case: {answer}");
        assert_eq!((opened.take().map(|outcome| outcome.is_ok()), replacing.open().0.as_deref()), (Some(name == "Two"), Some(name)), "case: {answer}");
    }
}

/// Covers NEWPROJ-094 and RECENTSLN-010: a new solution that cannot be read is noticed before anything closes, also when it is damaged while a question is
/// open. Before the question it is noticed without asking.
#[test]
fn open_when_the_new_solution_cannot_be_read_should_leave_everything_open() {
    for is_damaged_during_the_question in [false, true] {
        // Arrange
        let replacing = Replacing::new(CommandOrigin::User).expect("the solutions can be written");
        replacing.solutions.open_document("One/a.txt");
        replacing.solutions.open_view("heap", |view| (view.is_file, view.loss_on_closing) = (true, Some("2 snapshots")));
        let before = replacing.open();
        let damage = || fs::write(replacing.solutions.path("Two"), "<Solution").expect("the file can be written");
        if !is_damaged_during_the_question {
            damage();
        }

        // Act
        let (_opening, opened) = replacing.step(true);
        let kind = replacing.question();
        if is_damaged_during_the_question {
            damage();
            answer_with(&replacing.solutions.shell, "close");
        }

        // Assert
        let case = format!("damaged during the question: {is_damaged_during_the_question}");
        let outcome = opened.take();
        assert_eq!(kind, if is_damaged_during_the_question { LOSE_CONTENTS } else { "" }, "case: {case}");
        assert!(matches!(&outcome, Some(Err(SaveProblem::Failed(reason))) if reason.contains("could not be loaded")), "case: {case}: {outcome:?}");
        assert_eq!(replacing.open(), before, "case: {case}");
    }
}

/// Covers NEWPROJ-094 and OUTSIDE-103: a document whose file another program has changed is not written over without a question, and one that cannot be saved
/// ends the first step.
#[test]
fn ask_about_unsaved_when_a_document_cannot_simply_be_saved_should_say_so() {
    for is_changed_outside in [true, false] {
        // Arrange
        let replacing = Replacing::new(CommandOrigin::User).expect("the solutions can be written");
        let document = replacing.solutions.open_document("One/a.txt");
        replacing.solutions.shell.change(&document);
        if is_changed_outside {
            replacing.solutions.shell.change_on_disk(&document, "theirs");
        } else {
            replacing.solutions.shell.fail_saving(&document, "the disk is full");
        }

        // Act
        let (_asking, asked) = replacing.step(false);
        answer_with(&replacing.solutions.shell, "save");
        let kind = replacing.question();
        answer_with(&replacing.solutions.shell, "cancel");

        // Assert
        let case = format!("changed outside: {is_changed_outside}");
        assert_eq!(kind, if is_changed_outside { SAVE_OVER_CHANGES } else { "" }, "case: {case}");
        let is_right = match asked.take() {
            Some(Err(SaveProblem::Cancelled(_))) => is_changed_outside,
            Some(Err(SaveProblem::Failed(reason))) => !is_changed_outside && reason.contains("the disk is full"),
            Some(Ok(())) | None => false,
        };
        assert!(is_right, "case: {case}");
        assert_eq!(replacing.open().0.as_deref(), Some("One"), "case: {case}");
    }
}

/// Covers NEWPROJ-096: when the step is given up, its question closes.
#[test]
fn ask_about_unsaved_when_it_is_dropped_should_withdraw_its_question() {
    // Arrange
    let replacing = Replacing::new(CommandOrigin::User).expect("the solutions can be written");
    let document = replacing.solutions.open_document("One/a.txt");
    replacing.solutions.shell.change(&document);
    let (asking, asked) = replacing.step(false);
    let before = number(&replacing.solutions.shell);

    // Act
    drop(asking);
    replacing.solutions.shell.context.run_until_parked();

    // Assert
    assert!(!before.is_empty() && number(&replacing.solutions.shell).is_empty());
    assert_eq!((asked.take(), replacing.open().0.as_deref()), (None, Some("One")));
}

/// Covers NEWPROJ-098 and RECENTSLN-012: an agent opens nothing outside of its folders, and nothing closes for it. An agent whose folders do not have the new
/// solution cannot let a person's go on either.
#[test]
fn open_when_the_new_solution_is_outside_the_agents_folders_should_refuse_it() {
    // Arrange
    let of_an_agent = Replacing::new(AGENT).expect("the solutions can be written");
    let of_a_person = Replacing::new(CommandOrigin::User).expect("the solutions can be written");
    for replacing in [&of_an_agent, &of_a_person] {
        replacing.solutions.shell.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]);
        });
    }
    let document = of_a_person.solutions.open_document("One/a.txt");
    of_a_person.solutions.shell.change(&document);
    let (_asking, asked) = of_a_person.step(false);

    // Act
    let (_opening, opened) = of_an_agent.step(true);
    let answered = of_a_person.solutions.answer_as_agent(&[OPEN_SOLUTIONS], "save");

    // Assert
    assert!(matches!(opened.take(), Some(Err(SaveProblem::Failed(reason))) if reason.contains("outside the folders")));
    assert_eq!(of_an_agent.open().0.as_deref(), Some("One"));
    assert!(matches!(answered, CommandOutcome::Failed { message } if message.contains("outside the folders")));
    assert_eq!((asked.take(), of_a_person.question().as_str(), of_a_person.origin()), (None, SAVE_CHANGES, None), "the question stays");
}
