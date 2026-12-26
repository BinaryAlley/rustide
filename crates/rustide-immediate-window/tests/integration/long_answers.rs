//! Integration tests for answers with very long lines, which are made ready away from the UI thread and shown in part (IMMEDIATE-005, IMMEDIATE-012).

use std::{
    cell::Cell,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use rustide_commands::CommandOutcome;
use rustide_user_interface::{DebugService, DebuggedExpression};
use serde_json::json;

use crate::immediate_shell::{ImmediateShell, evaluated, line, member};

/// The most characters that a line of an answer has in the sheet.
const LONGEST: usize = 10_000;

/// How long the test waits for the fake debugger. It only guards against a test hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// Lets the application work, one piece of work after the other, until the debugger has just told its next answer, and returns whether that happened in time.
fn work_until_the_answer_comes(shell: &ImmediateShell) -> bool {
    let has_come = Rc::new(Cell::new(false));
    let told = Rc::clone(&has_come);
    let _subscription = shell.context.update(|app| {
        let debugger = DebugService::global(app);
        app.subscribe(&debugger, move |_, _: &DebuggedExpression, _| told.set(true))
    });
    let deadline = Instant::now() + WAIT_LIMIT;
    while !has_come.get() && Instant::now() < deadline {
        if !shell.context.dispatcher.tick(false) {
            thread::park_timeout(Duration::from_millis(5));
        }
    }
    has_come.get()
}

/// Covers IMMEDIATE-005: of a line of an answer with more characters than a line is shown with, the sheet has the beginning, and a remark says how many are
/// missing. One that has just as many is whole. The same holds for the line of a member.
#[test]
fn run_last_line_when_the_answer_has_a_very_long_line_should_show_it_in_part() {
    // Arrange
    let (shell, _program) = ImmediateShell::paused().expect("the program pauses");
    let shown = "\u{e9}".repeat(LONGEST);
    shell.fake_adapter.set_values("whole", &[&shown]);
    shell.fake_adapter.set_values("longer", &[&format!("{shown}ab")]);
    shell.fake_adapter.set_values("list", &["List"]);
    shell.fake_adapter.set_value_members("list", 9);
    shell.fake_adapter.set_variables(9, vec![member("a", &shown), member("b", "1")]);

    // Act
    let [whole, longer, list] = ["whole", "longer", "list"].map(|text| shell.enter(text));

    // Assert
    assert!(whole == [line("whole", "input"), line(&shown, "answer")], "a line that fits is not whole");
    let remark = line("2 more characters of this line are not shown.", "message");
    assert!(longer == [line("longer", "input"), line(&shown, "answer"), remark], "a longer line is not shown in part: {} lines", longer.len());
    let lengths: Vec<_> = list.iter().map(|(text, kind)| (text.chars().count(), kind.as_str())).collect();
    let remark_length = "7 more characters of this line are not shown.".len();
    assert_eq!(lengths, [(4, "input"), (4, "answer"), (LONGEST, "answer"), (remark_length, "message"), (8, "answer")]);
}

/// Covers IMMEDIATE-012 with IMMEDIATE-005: an answer that has come is made ready away from the UI thread, and until it is written the input counts as
/// awaited. Given up then, nothing of it is written, the lines behind it are not run, and the next input is.
#[test]
fn cancel_evaluation_when_the_answer_is_made_ready_should_write_nothing_of_it() {
    // Arrange
    let (shell, program) = ImmediateShell::paused().expect("the program pauses");
    shell.set_clipboard("depth\nname");
    shell.run("immediate.paste", &[]);

    // Act
    let has_come = work_until_the_answer_comes(&shell);
    let meanwhile = (shell.sheet().get("isEvaluating").cloned(), shell.lines());
    let given_up = shell.run("immediate.cancel-evaluation", &[]);
    let after = shell.lines();
    let next = shell.enter("name");

    // Assert
    assert!(has_come, "the debugger does not answer");
    assert_eq!(meanwhile, (Some(json!(true)), vec![line("depth", "input")]));
    assert_eq!((given_up, after.len(), after.last().map(|(_, kind)| kind.as_str())), (CommandOutcome::Completed, 2, Some("message")), "{after:?}");
    assert_eq!(next, [line("name", "input"), line("\"Tamsel\"", "answer")]);
    assert_eq!(evaluated(&program), ["depth", "name"]);
}
