//! Hostile-input tests for the words with which a debugger refuses what a command of a session asks (specs/debugger/running-and-stepping.md, DEBUGRUN-083 with
//! DEBUGRUN-075 and DEBUGRUN-076): they can be as long as a message of the protocol and hold any character.

use rustide_commands::CommandOutcome;
use rustide_debug_adapter::fixtures::FakeDebugAdapter;
use serde_json::json;

use crate::debugging_shell::{BREAK_ALL, CONTINUE, DebuggingShell, STEP_INTO, STEP_OUT, STEP_OVER};

/// How many characters of the words of a debugger are told (DEBUGRUN-083).
const MAXIMUM_CHARACTERS: usize = 4096;

/// A character that nothing of Rustide's own words has.
const MARK: char = '🦀';

/// The commands that a debugger can refuse, each with the state of the session in which it runs and the request that it sends.
const REFUSED_COMMANDS: [(&str, &str, &str); 5] = [
    (CONTINUE, "paused", "continue"),
    (STEP_INTO, "paused", "stepIn"),
    (STEP_OVER, "paused", "next"),
    (STEP_OUT, "paused", "stepOut"),
    (BREAK_ALL, "running", "pause"),
];

/// Runs `command` in a session in `state` whose debugger refuses the request `request` saying `words`, and returns what the status bar says then.
///
/// # Errors
///
/// Returns what did not happen: the shell could not be set up, the command failed by itself, or the refusal was not told or changed the session.
fn told_after_refusal((command, state, request): (&'static str, &str, &str), words: &str) -> Result<String, String> {
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.refuse(request, words);
    let debugging = DebuggingShell::with_debugger(fake_adapter)?;
    let _program = if state == "paused" { debugging.start_paused()? } else { debugging.start_running()? };
    let outcome = debugging.shell.run(command);
    let is_told = debugging.shell.wait_until_shown(|waiting| waiting.status_bar().contains(MARK));
    let session = debugging.session();
    if outcome == CommandOutcome::Completed && is_told && session.get("state") == Some(&json!(state)) {
        Ok(debugging.shell.status_bar())
    } else {
        Err(format!("{command}: {outcome:?}, the status bar says {:?}, the session is {session}", debugging.shell.status_bar()))
    }
}

/// Covers DEBUGRUN-083 (decision, 2026-12-24): each control character in the words with which a debugger refuses a step, a pause or to go on is a space in
/// the status bar, and a carriage return with a line feed is one.
///
/// What is wrong: the words are taken over with every character that the debugger chose.
#[test]
fn command_when_the_debugger_refuses_it_in_words_with_control_characters_should_tell_a_space_for_each() {
    // Arrange
    let words = format!("{MARK}one\r\ntwo\nthree\u{1b}four\0five\tsix\u{85}seven\u{9b}eight");
    let expected = format!("{MARK}one two three four five six seven eight");

    // Act
    let told = REFUSED_COMMANDS.map(|refused| (refused.0, told_after_refusal(refused, &words).expect("the refusal is told")));

    // Assert
    let wrong: Vec<String> = told.iter().filter(|(_, text)| !text.contains(&expected)).map(|(command, text)| format!("{command}: {text:?}")).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Covers DEBUGRUN-083 (decision, 2026-12-24): the words with which a debugger refuses a step, a pause or to go on are cut after 4,096 characters, and words
/// that are not longer are there in full.
///
/// What is wrong: the words are taken over in whatever length the debugger chose.
#[test]
fn command_when_the_debugger_refuses_it_in_long_words_should_tell_only_the_first_of_them() {
    let mut wrong = Vec::new();
    for character_count in [MAXIMUM_CHARACTERS, MAXIMUM_CHARACTERS + 1, 9_000] {
        for refused in REFUSED_COMMANDS {
            // Arrange
            let words = MARK.to_string().repeat(character_count);

            // Act
            let told = told_after_refusal(refused, &words).expect("the refusal is told");

            // Assert
            let told_count = told.chars().filter(|&character| character == MARK).count();
            if told_count != character_count.min(MAXIMUM_CHARACTERS) {
                wrong.push(format!("{}: {told_count} of {character_count} characters", refused.0));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
