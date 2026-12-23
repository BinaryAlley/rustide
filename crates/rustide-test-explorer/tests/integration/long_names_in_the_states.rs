//! Integration tests for what the states tell of a test whose names a hostile test project made very long (TESTEXP-130 and TESTEXP-112).

use std::path::PathBuf;

use rustide_commands::CommandOutcome;
use rustide_test_explorer::fixtures::{TestItemFixture, TestItemOverrides};
use rustide_testkit::Override;
use serde_json::{Value, json};

use crate::test_explorer_shell::{EXPAND_ALL, PROJECT, SELECT, TestExplorerShell, WINDOW_STATE, text_in};

/// The number of characters after which a state cuts a text (TESTEXP-130).
const LONGEST_TEXT: usize = 4_096;

/// Returns the number of characters of the longest text in `value`, at any depth.
fn longest_text_in(value: &Value) -> usize {
    match value {
        Value::String(text) => text.chars().count(),
        Value::Object(fields) => fields.values().map(longest_text_in).max().unwrap_or(0),
        Value::Array(items) => items.iter().map(longest_text_in).max().unwrap_or(0),
        Value::Null | Value::Bool(_) | Value::Number(_) => 0,
    }
}

/// Covers TESTEXP-130 and TESTEXP-112: a text of any length that a test program sends makes no state long, since a state cuts a text after 4,096 characters.
/// This fails: the name and the fully qualified name of a test are told in full, in the rows of the list and in the details.
#[test]
fn states_when_a_test_has_very_long_names_should_hold_no_text_of_more_than_4096_characters() {
    // Arrange
    let long_name = "x".repeat(100_000);
    let test = TestItemFixture::default().create_with(TestItemOverrides {
        project_path: Override::Fixed(PathBuf::from(PROJECT)),
        target_framework: Override::Fixed("net11.0".to_owned()),
        namespace_name: Override::Fixed(None),
        class_name: Override::Fixed(None),
        method_name: Override::Fixed(None),
        name: Override::Fixed(long_name.clone()),
        fully_qualified_name: Override::Fixed(long_name),
        source: Override::Fixed(None),
        traits: Override::Fixed(Vec::new()),
        ..TestItemOverrides::default()
    });
    let shell = TestExplorerShell::with_tests(vec![test]).expect("the shell can be set up");
    shell.run(EXPAND_ALL, &[]);
    let key_of_the_test = shell.rows().get(1).map_or_default(|row| text_in(row, "key"));

    // Act
    let selected = shell.run(SELECT, &[("row", &key_of_the_test), ("selection", "only")]);
    let rows = Value::Array(shell.rows());
    let window = shell.state(WINDOW_STATE);

    // Assert
    assert_eq!(selected, CommandOutcome::Completed, "the test is the second row: {}", rows.as_array().map_or(0, Vec::len));
    assert_eq!(window.pointer("/details/kind"), Some(&json!("test")), "the details show the test");
    assert!(longest_text_in(&rows) <= LONGEST_TEXT, "a row tells a text of {} characters", longest_text_in(&rows));
    assert!(longest_text_in(&window) <= LONGEST_TEXT, "the window tells a text of {} characters", longest_text_in(&window));
}
