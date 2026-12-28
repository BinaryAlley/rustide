//! Hostile-input tests for the sheet: texts that would show something else than what is run, texts that are too long, and what a program answers
//! (IMMEDIATE-005, IMMEDIATE-014, IMMEDIATE-022).

use crate::immediate_shell::{ImmediateShell, evaluated, line, member};

/// Covers IMMEDIATE-022: a person gets none of these texts into the sheet either, with any command that takes one. The reason repeats nothing of the text, and
/// what was there stays.
#[test]
fn set_last_line_when_the_text_is_hostile_should_be_refused() {
    // Arrange
    let (shell, program) = ImmediateShell::paused().expect("the program pauses");
    shell.run("immediate.set-last-line", &[("text", "half")]);
    let long = "9".repeat(65_537);
    let texts = ["wombat\0", "wombat\u{1b}[2J", "wombat\u{85}", "wombat\u{2028}x", "wombat\u{2029}x", "wombat\u{202e}x", "wombat\u{2066}x", &long];

    for text in texts {
        shell.set_clipboard(text);

        // Act
        let refusals = [
            shell.refusal("immediate.set-last-line", &[("text", text)]),
            shell.refusal("immediate.paste", &[]),
            shell.refusal("debug.evaluate-immediate", &[("text", text)]),
        ];

        // Assert
        assert!(refusals.iter().all(|refusal| !refusal.is_empty() && !refusal.contains("wombat") && refusal.len() < 200), "{refusals:?}");
        assert_eq!((shell.last_line().as_str(), shell.lines()), ("half", Vec::new()));
    }
    let two_lines = shell.refusal("immediate.set-last-line", &[("text", "depth\nname")]);
    assert!(two_lines.contains("one line"), "{two_lines}");
    assert_eq!(evaluated(&program), Vec::<String>::new());
}

/// Covers IMMEDIATE-022: the longest text that is allowed is run, counted in characters and not in bytes.
#[test]
fn evaluate_immediate_when_the_text_has_as_many_characters_as_allowed_should_run_it() {
    // Arrange
    let (shell, program) = ImmediateShell::paused().expect("the program pauses");
    let longest = "ä".repeat(65_536);

    // Act
    shell.run("debug.evaluate-immediate", &[("text", &longest)]);
    let is_over = shell.wait_for_the_answer();

    // Assert
    assert!(is_over);
    assert_eq!(evaluated(&program), [longest]);
}

/// Covers IMMEDIATE-005 with DEBUGRUN-026: a value of several lines takes as many lines of the sheet, however its lines end, and an answer that is too long to
/// be kept is said to be so.
#[test]
fn run_last_line_when_the_answer_is_unusual_should_keep_the_sheet_a_sheet_of_lines() {
    // Arrange
    let (shell, _program) = ImmediateShell::paused().expect("the program pauses");
    shell.fake_adapter.set_values("verse", &["one\r\ntwo\rthree\n"]);
    shell.fake_adapter.set_values("list", &["List"]);
    shell.fake_adapter.set_value_members("list", 9);
    shell.fake_adapter.set_variables(9, vec![member("a", "x\ny")]);
    shell.fake_adapter.set_values("huge", &["9".repeat(17_000_000).as_str()]);

    // Act
    let [verse, list, huge] = ["verse", "list", "huge"].map(|text| shell.enter(text));

    // Assert
    assert_eq!(verse, [line("verse", "input"), line("one", "answer"), line("two", "answer"), line("three", "answer")]);
    assert_eq!(list, [line("list", "input"), line("List", "answer"), line("    a: x", "answer"), line("y", "answer")]);
    assert!(matches!(huge.as_slice(), [_, (text, kind)] if text.contains("too long") && kind == "message"), "{huge:?}");
}

/// Covers IMMEDIATE-005 and DEBUGRUN-151: an input that would end the debugger is answered with a reason like any other that is refused, the debugger does not
/// get it, and the next input runs.
#[test]
fn run_last_line_when_the_input_would_end_the_debugger_should_say_why_and_go_on() {
    // Arrange
    let (shell, program) = ImmediateShell::paused().expect("the program pauses");
    let brackets = "(".repeat(2_000);

    for text in ["wombat + 😀", "\"\\ud83d\"", &brackets] {
        // Act
        let written = shell.enter(text);

        // Assert
        assert!(
            matches!(written.as_slice(), [(input, _), (answer, kind)] if input == text && answer.starts_with("Not sent to the debugger") && kind == "error"),
            "{written:?}"
        );
    }
    assert_eq!(shell.enter("depth"), [line("depth", "input"), line("4", "answer")]);
    assert_eq!(evaluated(&program), ["depth"]);
}
