//! Unit tests for the rules of branch names.

use crate::branch_name::{branch_name_problem, name_rules_problem, typed_name};

#[test]
fn typed_name_when_text_has_spaces_should_turn_them_into_hyphens() {
    // Arrange
    let text = "feature cart total";

    // Act
    let name = typed_name(text);

    // Assert
    assert_eq!(name, "feature-cart-total");
}

#[test]
fn name_rules_problem_when_the_name_is_valid_should_return_none() {
    // Arrange
    let valid = ["main", "feature/cart-total", "release-1.2", "topic.with.dots", "a@b", "über"];

    // Act
    let problems: Vec<Option<&'static str>> = valid.iter().map(|name| name_rules_problem(name)).collect();

    // Assert
    assert_eq!(problems, [None, None, None, None, None, None]);
}

#[test]
fn name_rules_problem_when_the_name_breaks_git_rules_should_say_what_is_wrong() {
    // Arrange
    let cases = [
        ("", "Enter a branch name."),
        ("-dash", "begin with a dash"),
        ("@", "just @"),
        ("a b", "spaces"),
        ("a\tb", "control characters"),
        ("a~b", "~ ^ : ? * [ \\"),
        ("a..b", "two dots"),
        ("a.", "dots"),
        ("a@{b", "@{"),
        ("/a", "slash"),
        ("a/", "slash"),
        ("a//b", "slash"),
        (".", "dot"),
        (".hidden", "dot"),
        ("a/.lock", "dot"),
        ("a/b.lock", ".lock"),
        ("a/lock.b", "ok"),
    ];

    for (name, expected) in cases {
        // Act
        let problem = name_rules_problem(name);

        // Assert
        if expected == "ok" {
            assert_eq!(problem, None, "case: {name:?}");
        } else {
            assert!(problem.is_some_and(|problem| problem.contains(expected)), "case: {name:?}: {problem:?}");
        }
    }
}

#[test]
fn branch_name_problem_when_the_branch_exists_should_say_so() {
    // Arrange
    let existing = ["main", "feature/cart-total"];

    // Act
    let duplicate = branch_name_problem("feature/cart-total", &existing, None);
    let renamed_itself = branch_name_problem("feature/cart-total", &existing, Some("feature/cart-total"));
    let prefix = branch_name_problem("feature", &existing, None);
    let child = branch_name_problem("feature/cart-total/taxes", &existing, None);
    let invalid = branch_name_problem("bad name", &existing, None);

    // Assert
    assert_eq!(duplicate.as_deref(), Some("A branch with this name exists already."));
    assert_eq!(renamed_itself, None);
    assert_eq!(prefix.as_deref(), Some("Another branch's name stands in the way of this one."));
    assert_eq!(child.as_deref(), Some("Another branch's name stands in the way of this one."));
    let has_spaces = invalid.as_deref().is_some_and(|problem| problem.contains("spaces"));
    assert!(has_spaces, "{invalid:?}");
}
