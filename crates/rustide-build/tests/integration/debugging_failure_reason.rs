//! Hostile-input tests for the reason of a session that failed (specs/debugger/running-and-stepping.md, DEBUGRUN-083 with DEBUGRUN-026): it holds the words of
//! a debugger, which can be as long as a message of the protocol and hold any character. Line breaks are tested with the hostile debugger.

use rustide_debug_adapter::fixtures::FakeDebugAdapter;
use serde_json::Value;

use crate::debugging_shell::{DebuggingShell, START};

/// How many characters of the words of a debugger the reason holds (DEBUGRUN-083).
const MAXIMUM_CHARACTERS: usize = 4096;

/// A character that nothing of Rustide's own words has. It takes four bytes, and two units where text is counted in those of UTF-16, so that it shows what is
/// counted.
const MARK: char = '🦀';

/// Returns the four places that tell the reason after a debugger refused to start the program saying `words`, each with what it is called and its text. The
/// place in the output is its one line that has a character of `words` which none of Rustide's own lines has.
///
/// # Errors
///
/// Returns what did not happen.
fn places_after_refusal(words: &str) -> Result<[(&'static str, String); 4], String> {
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.refuse("launch", words);
    let debugging = DebuggingShell::with_debugger(fake_adapter)?;
    debugging.start_with(START)?;
    if !debugging.wait_for_start("notStarted") || !debugging.shell.wait_until_shown(|waiting| waiting.lines().iter().any(|line| line.contains(MARK))) {
        return Err(format!("the start did not fail with a line in the output: {}", debugging.newest_start()));
    }
    let (session, start) = (debugging.session(), debugging.newest_start());
    let text_of = |reason: Option<&Value>| reason.and_then(Value::as_str).unwrap_or_default().to_owned();
    let told_lines: Vec<String> = debugging.shell.lines().into_iter().filter(|line| line.contains(MARK)).collect();
    Ok([
        ("the reason of lastEnd in debug.session", text_of(session.pointer("/lastEnd/reason"))),
        ("the reason of the start in debug.starts", text_of(start.get("reason"))),
        ("the status bar", debugging.shell.status_bar()),
        ("the output", told_lines.join("\n")),
    ])
}

/// Covers DEBUGRUN-083: the words of a debugger are cut after 4,096 characters, however many bytes a character has, and words that are not longer are there in
/// full. That holds for the status bar, the output, `debug.session` and `debug.starts` alike.
///
/// What is wrong: the words are taken over in whatever length the debugger chose.
#[test]
fn session_when_the_words_of_the_debugger_are_long_should_tell_only_the_first_of_them_everywhere() {
    let mut wrong = Vec::new();
    for character_count in [1, MAXIMUM_CHARACTERS - 1, MAXIMUM_CHARACTERS, MAXIMUM_CHARACTERS + 1, 9_000] {
        // Arrange
        let words = MARK.to_string().repeat(character_count);

        // Act
        let places = places_after_refusal(&words).expect("the start fails");

        // Assert
        for (place, text) in places {
            let told_count = text.chars().filter(|&character| character == MARK).count();
            if told_count != character_count.min(MAXIMUM_CHARACTERS) {
                wrong.push(format!("{place}: {told_count} of {character_count} characters"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Covers DEBUGRUN-083: each control character in the words of a debugger, such as the beginning of a terminal sequence, a tab or one of the second set of
/// Unicode, is a space in the reason. That holds for the status bar, the output, `debug.session` and `debug.starts` alike.
///
/// What is wrong: the words are taken over with every character that the debugger chose.
#[test]
fn session_when_the_words_of_the_debugger_have_control_characters_should_tell_a_space_for_each_everywhere() {
    let cases = [
        ("an escape", '\u{1b}'),
        ("a zero", '\0'),
        ("a bell", '\u{7}'),
        ("a backspace", '\u{8}'),
        ("a tab", '\t'),
        ("a form feed", '\u{c}'),
        ("a delete", '\u{7f}'),
        ("a next line", '\u{85}'),
        ("a control sequence introducer", '\u{9b}'),
    ];

    let mut wrong = Vec::new();
    for (case, character) in cases {
        // Arrange
        let words = format!("{MARK}before{character}after{MARK}");

        // Act
        let places = places_after_refusal(&words).expect("the start fails");

        // Assert
        let expected = format!("{MARK}before after{MARK}");
        wrong.extend(places.into_iter().filter(|(_, text)| !text.contains(&expected)).map(|(place, text)| format!("{case}, {place}: {text:?}")));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
