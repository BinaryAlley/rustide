//! Unit tests for taking a command apart into words (GITBASE-101, "What a command names").

use crate::command_words::{CommandWord, command_words};

/// The folder of the user in these tests.
const HOME: &str = "/home/ada";

/// Returns the texts of the words of `command`, and which of them hold something unknown.
fn words(command: &str) -> Vec<(String, bool)> {
    command_words(command, Some(HOME)).into_iter().map(|CommandWord { text, has_unknown }| (text, has_unknown)).collect()
}

/// Returns `texts` as words that hold nothing unknown.
fn known(texts: &[&str]) -> Vec<(String, bool)> {
    texts.iter().map(|text| ((*text).to_owned(), false)).collect()
}

/// Covers quotes, escaped characters, what separates commands and the folder of the user.
#[test]
fn command_words_when_everything_is_known_should_return_what_the_program_gets() {
    let cases: [(&str, &[&str]); 14] = [
        ("", &[]),
        ("  sh   run ", &["sh", "run"]),
        ("sh 'a b'c \"d 'e'\"", &["sh", "a bc", "d 'e'"]),
        ("a\\ b \\'c", &["a b", "'c"]),
        ("a\\\nb", &["ab"]),
        ("\"a\\\\b\\\"c\\d\"", &["a\\b\"c\\d"]),
        ("\"a\\\nb\"", &["ab"]),
        ("cd tools&&./run;x|y>z", &["cd", "tools", "./run", "x", "y", "z"]),
        ("'' \"\"", &["", ""]),
        ("~/bin/x ~", &["/home/ada/bin/x", "/home/ada"]),
        ("$HOME/x \"${HOME}/y\"", &["/home/ada/x", "/home/ada/y"]),
        ("a~b '$HOME'", &["a~b", "$HOME"]),
        ("'not closed", &["not closed"]),
        ("\"not closed", &["not closed"]),
    ];
    for (command, expected) in cases {
        // Act
        let found = words(command);

        // Assert
        assert_eq!(found, known(expected), "case: {command}");
    }
}

/// Covers what the shell would put in: it is marked, and a command whose output is put in is taken apart as well.
#[test]
fn command_words_when_the_shell_puts_something_in_should_mark_it_and_read_inner_commands() {
    let cases: [(&str, &[(&str, bool)]); 9] = [
        ("$(git show)/x", &[("$/x", true), ("git", false), ("show", false)]),
        ("\"$(a (b) c)/x\"", &[("$/x", true), ("a", false), ("b", false), ("c", false)]),
        ("`run \\`it\\``/x", &[("$/x", true), ("run", false), ("$", true), ("it", false)]),
        ("\"`run`\"", &[("$", true), ("run", false)]),
        ("$TOOLS/x ${TOOLS}/y", &[("$/x", true), ("$/y", true)]),
        ("\"$@\"", &[("$@", true)]),
        ("~bob/x", &[("$bob/x", true)]),
        ("a/*.sh b? [c] {d,e}", &[("a/*.sh", true), ("b?", true), ("[c]", true), ("{d,e}", true)]),
        ("$(never closed", &[("$", true), ("never", false), ("closed", false)]),
    ];
    for (command, expected) in cases {
        // Act
        let found = words(command);

        // Assert
        let expected: Vec<(String, bool)> = expected.iter().map(|(text, has_unknown)| ((*text).to_owned(), *has_unknown)).collect();
        assert_eq!(found, expected, "case: {command}");
    }
}

/// Covers a computer on which nobody knows the folder of the user.
#[test]
fn command_words_when_the_folder_of_the_user_is_not_known_should_mark_it() {
    // Act
    let found = command_words("~/x $HOME/y", None);

    // Assert
    assert!(found.len() == 2 && found.iter().all(|word| word.has_unknown), "{found:?}");
}

/// Covers a hostile command: however many commands lie in each other, it ends, and what was not looked at is marked.
#[test]
fn command_words_when_commands_lie_deep_in_each_other_should_end_with_something_unknown() {
    // Arrange
    let command = "$(".repeat(100_000);

    // Act
    let found = words(&command);

    // Assert
    assert_eq!(found.last(), Some(&("$/".to_owned(), true)));
}
