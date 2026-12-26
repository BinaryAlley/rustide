//! Integration tests for an evaluation that takes long: what can be done meanwhile, giving it up, and a program that goes on or ends instead of answering
//! (IMMEDIATE-012).

use rustide_commands::CommandOutcome;
use serde_json::json;

use crate::immediate_shell::{ImmediateShell, evaluated, line};

/// Covers IMMEDIATE-012 and IMMEDIATE-022: while an answer is awaited the next line can be typed but not run, by Enter or by the command, and nothing changes
/// when that is tried. The answer comes as always.
#[test]
fn run_last_line_when_an_answer_is_awaited_should_be_refused() {
    // Arrange
    let (shell, program) = ImmediateShell::paused().expect("the program pauses");
    shell.fake_adapter.hold_next_value("Slow()", "1");
    shell.begin_input("Slow()");
    shell.run("immediate.set-last-line", &[("text", "depth")]);
    let before = shell.sheet();

    // Act
    let refusals = [shell.refusal("immediate.run-last-line", &[]), shell.refusal("debug.evaluate-immediate", &[("text", "name")])];
    let after = shell.sheet();
    let is_asked = shell.wait_until(|_| evaluated(&program) == ["Slow()"]);
    program.answer_late();
    let has_answer = shell.wait_for_the_answer();

    // Assert
    assert!(refusals.iter().all(|refusal| refusal.contains("answer")), "{refusals:?}");
    assert_eq!((after, before.get("isEvaluating")), (before.clone(), Some(&json!(true))));
    assert_eq!((is_asked, has_answer, shell.lines(), shell.last_line()), (true, true, vec![line("Slow()", "input"), line("1", "answer")], "depth".to_owned()));
}

/// Covers IMMEDIATE-012 and IMMEDIATE-020: giving an evaluation up says so below its input, drops the lines behind it and the answer that comes all the same,
/// and lets the next line run. Without an evaluation the command does nothing.
#[test]
fn cancel_evaluation_when_an_answer_is_awaited_should_give_it_up_with_the_lines_behind() {
    // Arrange
    let (shell, program) = ImmediateShell::paused().expect("the program pauses");
    let without_one = (shell.run("immediate.cancel-evaluation", &[]), shell.lines());
    shell.fake_adapter.hold_next_value("Slow()", "1");
    shell.run("debug.evaluate-immediate", &[("text", "Slow()\nname")]);
    let is_asked = shell.wait_until(|_| evaluated(&program) == ["Slow()"]);

    // Act
    let given_up = shell.run("immediate.cancel-evaluation", &[]);
    let after = (shell.sheet().get("isEvaluating").cloned(), shell.lines());
    program.answer_late();
    let next = shell.enter("depth");

    // Assert
    assert_eq!((without_one, is_asked, given_up), ((CommandOutcome::Completed, Vec::new()), true, CommandOutcome::Completed));
    let (is_evaluating, lines) = after;
    assert_eq!((is_evaluating, lines.first(), lines.len()), (Some(json!(false)), Some(&line("Slow()", "input")), 2));
    assert!(lines.last().is_some_and(|(_, kind)| kind == "message"), "{lines:?}");
    assert_eq!(next, [line("depth", "input"), line("4", "answer")]);
    assert_eq!(evaluated(&program), ["Slow()", "depth"]);
}

/// Covers IMMEDIATE-012 and the edge case of a program that ends through the input: when the program goes on or ends in place of an answer, a sentence below
/// the input says so, and the line behind it says that it did not run.
#[test]
fn run_last_line_when_the_program_does_not_answer_should_say_what_happened() {
    for (case, is_ending) in [("it runs on", false), ("it ends", true)] {
        // Arrange
        let (shell, program) = ImmediateShell::paused().expect("the program pauses");
        shell.fake_adapter.leave_unanswered("evaluate");
        shell.set_clipboard("Leave()\ndepth\nname");

        // Act
        let pasted = shell.run("immediate.paste", &[]);
        let is_asked = shell.wait_until(|_| evaluated(&program) == ["Leave()"]);
        if is_ending {
            program.exit(0);
        } else {
            program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
        }
        let is_over = shell.wait_for_the_answer();

        // Assert
        assert_eq!((pasted, is_asked, is_over), (CommandOutcome::Completed, true, true), "{case}");
        let lines = shell.lines();
        let kinds: Vec<&str> = lines.iter().map(|(_, kind)| kind.as_str()).collect();
        assert_eq!(kinds, ["input", "message", "input", "message"], "{case}: {lines:?}");
        assert_eq!((lines.first(), lines.get(2)), (Some(&line("Leave()", "input")), Some(&line("depth", "input"))), "{case}");
        assert_eq!(evaluated(&program), ["Leave()"], "{case}");
    }
}

/// Covers the edge case of several pasted lines: the next one begins when the answer to the one before is there.
#[test]
fn paste_when_the_text_has_several_lines_should_run_them_one_after_the_other() {
    // Arrange
    let (shell, program) = ImmediateShell::paused().expect("the program pauses");
    shell.fake_adapter.hold_next_value("Slow()", "1");
    shell.run("immediate.set-last-line", &[("text", "Slow")]);
    shell.set_clipboard("()\r\n  \r\nname\r\n");

    // Act
    shell.run("immediate.paste", &[]);
    let is_asked = shell.wait_until(|_| evaluated(&program) == ["Slow()"]);
    let meanwhile = (shell.lines(), shell.sheet().get("isEvaluating").cloned());
    program.answer_late();
    let is_over = shell.wait_for_the_answer();

    // Assert
    assert_eq!((is_asked, meanwhile, is_over), (true, (vec![line("Slow()", "input")], Some(json!(true))), true));
    assert_eq!(shell.lines(), [line("Slow()", "input"), line("1", "answer"), line("name", "input"), line("\"Tamsel\"", "answer")]);
    assert_eq!((evaluated(&program), shell.last_line()), (vec!["Slow()".to_owned(), "name".to_owned()], String::new()));
}
