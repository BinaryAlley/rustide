//! Integration tests that groups, line breaks and Preserve case arrive where the box replaces (QUICKFIND-022). The rules themselves, FINDFILES-056 and
//! FINDFILES-058, are tested in `rustide-text-search`.

use rustide_commands::CommandOutcome;

use crate::{
    quick_find_shell::QuickFindShell,
    replace_shell::{REPLACE_ALL, REPLACE_NEXT, ready_to_replace},
};

/// A replacement: the options that are on, the document, the text to find with the new one, and the document afterwards.
type Replacement = (&'static [&'static str], &'static str, (&'static str, &'static str), &'static str);

/// Covers QUICKFIND-022: both commands make the same of the new text.
#[test]
fn replace_when_the_new_text_has_groups_or_capitals_matter_should_follow_the_rules_of_replace_in_files() {
    let cases: [Replacement; 8] = [
        (&["useRegularExpressions"], "a=1", (r"(\w)=(\d)", "$2=$1"), "1=a"),
        (&["useRegularExpressions"], "a=1", (r"(?<name>\w)=(\d)", "${name}!"), "a!"),
        (&["useRegularExpressions"], "a=1\r\nb\r\n", ("=", r"\n"), "a\r\n1\r\nb\r\n"),
        (&["useRegularExpressions"], "one\ntwo\n", (r"one\r?\ntwo", "both"), "both\n"),
        (&[], "a=1", ("=", r"$1\n"), r"a$1\n1"),
        (&["preserveCase"], "TOTAL", ("total", "sum"), "SUM"),
        (&["preserveCase"], "Total", ("total", "sum"), "Sum"),
        (&[], "TOTAL", ("total", "sum"), "sum"),
    ];
    for command in [REPLACE_ALL, REPLACE_NEXT] {
        for (options, contents, texts, expected) in &cases {
            // Arrange
            let shell = ready_to_replace(contents, *texts).expect("the box opens");
            for option in *options {
                shell.choose(option, "true");
            }

            // Act
            replace(&shell, command);

            // Assert
            assert_eq!(shell.text(), *expected, "{command}: {texts:?} in {contents:?} with {options:?}");
        }
    }
}

/// Replaces the only match with `command`. Replace Next selects it first.
fn replace(shell: &QuickFindShell, command: &'static str) {
    if command == REPLACE_NEXT {
        shell.run(command, &[]);
    }
    shell.run(command, &[]);
}

/// Covers the edge case of empty matches: each gets the new text once, and the replacement comes to an end.
#[test]
fn replace_all_when_matches_are_empty_should_put_the_text_at_each_once() {
    // Arrange
    let shell = ready_to_replace("a\nb\nc", ("", "> ")).expect("the box opens");
    shell.choose("useRegularExpressions", "true");
    shell.choose("text", "^");

    // Act
    shell.run(REPLACE_ALL, &[]);

    // Assert
    assert_eq!(shell.text(), "> a\n> b\n> c");
}

/// Covers QUICKFIND-015 and QUICKFIND-024: without a text to find, or with an expression that is not valid, nothing can be replaced.
#[test]
fn replace_when_the_search_text_makes_no_sense_should_refuse_and_change_nothing() {
    for command in [REPLACE_ALL, REPLACE_NEXT] {
        for text in ["", "(cart"] {
            // Arrange
            let shell = ready_to_replace("(cart\n", (text, "bag")).expect("the box opens");
            shell.choose("useRegularExpressions", "true");
            shell.select(0..5);

            // Act
            let outcome = shell.run(command, &[]);

            // Assert
            assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command} with {text:?}: {outcome:?}");
            assert_eq!(shell.text(), "(cart\n", "{command} with {text:?}");
        }
    }
}
