//! Integration tests for expressions of watches that are too long only because of spaces inside of them (VARIABLES-119, VARIABLES-130).

use rustide_commands::CommandOutcome;

use crate::{
    quick_watch::{EVALUATE, OPEN, SET, run},
    variables_shell::failure,
    watch_shell::{WatchShell, evaluated},
};

/// Returns an expression of more than 4,096 characters, whose part within the limit ends in spaces.
fn long_sum() -> String {
    format!("total{}+ 1", " ".repeat(4_100))
}

/// Covers VARIABLES-119 and VARIABLES-139: an expression that is too long is refused with the reason. If this one were cut off after `total`, a row would show
/// the value of another expression than the one that was given.
#[test]
fn add_when_the_limit_falls_among_spaces_should_be_refused_and_not_cut_off() {
    for (command, name) in [("watch.add", "expression"), ("watch.add-text", "text")] {
        // Arrange
        let (watched, program) = WatchShell::paused().expect("the program is paused");
        watched.knows_variable("total", &["4"]);

        // Act
        let outcome = watched.shell.run(command, &[(name, &long_sum()), ("window", "watch-1")]);
        watched.settle();

        // Assert
        assert_eq!((watched.names(), evaluated(&program)), (Vec::new(), Vec::new()), "{command}: {outcome:?}");
        assert!(failure(&outcome).contains("4,096"), "{command}: {outcome:?}");
    }
}

/// Covers VARIABLES-119 and VARIABLES-139: a watch keeps its expression when the new one is too long.
#[test]
fn change_when_the_limit_falls_among_spaces_should_keep_the_watch() {
    // Arrange
    let (watched, _program) = WatchShell::paused().expect("the program is paused");
    watched.knows_variable("total", &["4"]);
    watched.knows_variable("count", &["2"]);
    watched.add("count");
    let id = watched.id_of("count");

    // Act
    let outcome = watched.shell.run("watch.change", &[("row", &id), ("expression", &long_sum()), ("window", "watch-1")]);
    watched.settle();

    // Assert
    assert_eq!(watched.names(), ["count"], "{outcome:?}");
    assert!(failure(&outcome).contains("4,096"), "{outcome:?}");
}

/// Covers VARIABLES-119 and VARIABLES-123: Quick Watch evaluates no part of an expression that is too long.
#[test]
fn quick_watch_when_the_limit_falls_among_spaces_should_evaluate_nothing() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    watched.knows_variable("count", &["2"]);
    watched.knows_variable("total", &["4"]);
    run(&watched, OPEN, &[("expression", "count")]);

    // Act
    let set = run(&watched, SET, &[("expression", &long_sum())]);
    let begun = if set == CommandOutcome::Completed { run(&watched, EVALUATE, &[]) } else { set.clone() };

    // Assert
    assert_eq!(evaluated(&program), ["count"], "{set:?}, {begun:?}");
}

/// Covers VARIABLES-139: spaces at the ends count too, and so does a line of a pasted text with nothing else in it. Nothing of the text is added then.
#[test]
fn add_when_there_are_too_many_spaces_around_it_should_be_refused() {
    let spaces = " ".repeat(4_100);
    let cases = [("watch.add", "expression", format!("total{spaces}")), ("watch.add-text", "text", format!("total\n{spaces}\ncount"))];
    for (command, name, text) in cases {
        // Arrange
        let (watched, _program) = WatchShell::paused().expect("the program is paused");

        // Act
        let outcome = watched.shell.run(command, &[(name, &text), ("window", "watch-1")]);
        watched.settle();

        // Assert
        assert!(failure(&outcome).contains("4,096"), "{command}: {outcome:?}");
        assert!(watched.names().is_empty(), "{command}: {:?}", watched.names());
    }
}
