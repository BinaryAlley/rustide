//! Hostile-input tests for a debugged program that writes much and never ends a line (specs/debugger/running-and-stepping.md, DEBUGRUN-006 with DEBUGRUN-025).

use crate::debugging_shell::DebuggingShell;

/// How much the program writes at once.
const PIECE_LENGTH: usize = 1024 * 1024;

/// How many pieces it writes: much more than a line that somebody could read.
const PIECE_COUNT: usize = 8;

/// The letter that the program writes. No line of Rustide's own has it.
const LETTER: &str = "ß";

/// Covers DEBUGRUN-006 and DEBUGRUN-025 with AGENTS.md rules 24 and 30: what the program writes goes to the output "Debug" as it comes. A program that writes
/// megabytes without a line end, such as one that draws its progress with carriage returns, is seen there while it runs, and not only once it has ended.
///
/// What is wrong: text without a line end is kept back without a limit until the session ends, and all of it is looked through again with each piece.
#[test]
fn output_when_the_program_writes_megabytes_without_a_line_end_should_show_them_while_it_runs() {
    // Arrange
    let (debugging, program) = DebuggingShell::in_state("running").expect("the program runs");
    let program = program.expect("a running session has a program");
    let piece = LETTER.repeat(PIECE_LENGTH / LETTER.len());

    // Act
    for _ in 0..PIECE_COUNT {
        program.write("stdout", &piece);
    }
    // What the debugger tells after the text shows that the text has arrived.
    program.report("thread", serde_json::json!({ "reason": "exited", "threadId": 77 }));
    let has_arrived = debugging.shell.wait_until(|waiting| waiting.lines().iter().any(|line| line.contains("77")));
    let is_shown = debugging.shell.wait_until_shown(|waiting| waiting.lines().iter().any(|line| line.contains(LETTER)));

    // Assert
    assert!(has_arrived, "the debugger's messages do not arrive");
    assert!(is_shown, "nothing of what the program wrote is in the output while it runs");
}
