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

/// Covers VARIABLES-119: an expression that is too long is refused with the reason. This one is cut off after `total` and accepted, so that a row shows the
/// value of another expression than the one that was given.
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

/// Covers VARIABLES-119: a watch keeps its expression when the new one is too long. This one is cut off and replaces it.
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

/// Covers VARIABLES-119 and VARIABLES-123: Quick Watch evaluates no part of an expression that is too long. This one is cut off and evaluated.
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
