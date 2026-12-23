//! Integration tests for what the states tell of a test whose names a hostile test project made very long, and for how such a test is still selected and
//! run (TESTEXP-110, TESTEXP-112 and TESTEXP-130).

use std::path::PathBuf;

use rustide_commands::CommandOutcome;
use rustide_host_protocol::TestOutcome;
use rustide_test_explorer::{
    TestItem,
    fixtures::{TestItemFixture, TestItemOverrides},
};
use rustide_testkit::Override;
use serde_json::{Value, json};

use crate::{
    running_tests::{has_ended, play_run},
    test_explorer_shell::{EXPAND_ALL, PROJECT, RUN_STATE, SCORE_TESTS, SELECT, TestExplorerShell, WINDOW_STATE, sample_tests, text_in},
    test_host::{FRAMEWORK, asked_identifiers, run_request},
};

/// The number of characters after which a state cuts a text (TESTEXP-130).
const LONGEST_TEXT: usize = 4_096;

/// The fields of a row that say whether a text of the row was cut, each after the field that it stands beside.
const CUT_FIELDS: [(&str, &str); 5] = [
    ("name", "isNameCut"),
    ("fullyQualifiedName", "isFullyQualifiedNameCut"),
    ("project", "isProjectCut"),
    ("targetFramework", "isTargetFrameworkCut"),
    ("file", "isFileCut"),
];

/// Returns the number of characters of the longest text in `value`, at any depth.
fn longest_text_in(value: &Value) -> usize {
    match value {
        Value::String(text) => text.chars().count(),
        Value::Object(fields) => fields.values().map(longest_text_in).max().unwrap_or(0),
        Value::Array(items) => items.iter().map(longest_text_in).max().unwrap_or(0),
        Value::Null | Value::Bool(_) | Value::Number(_) => 0,
    }
}

/// Returns a text that begins with `start` and is longer than a state keeps. Its other letters take two bytes each, so that what is counted must be characters.
fn too_long(start: &str) -> String {
    format!("{start}{}", "é".repeat(LONGEST_TEXT))
}

/// Returns what a state keeps of `text`: its first [`LONGEST_TEXT`] characters.
fn kept_of(text: &str) -> String {
    text.chars().take(LONGEST_TEXT).collect()
}

/// Returns two cases of one test method. Every name and every path of them is longer than a state keeps.
fn cases_with_long_texts() -> Vec<TestItem> {
    let mut fixture = TestItemFixture::default();
    let case_named = |case: &str| {
        fixture.create_with(TestItemOverrides {
            project_path: Override::Fixed(PathBuf::from(format!("/shop/Long/{}.csproj", too_long("Project")))),
            target_framework: Override::Fixed(too_long("net")),
            namespace_name: Override::Fixed(Some(too_long("Namespace"))),
            class_name: Override::Fixed(Some(too_long("Class"))),
            method_name: Override::Fixed(Some(too_long("Method"))),
            name: Override::Fixed(too_long(case)),
            fully_qualified_name: Override::Fixed(too_long("Full.Name")),
            source: Override::Fixed(Some((PathBuf::from(format!("/shop/Long/{}.cs", too_long("File"))), 7))),
            traits: Override::Fixed(Vec::new()),
            ..TestItemOverrides::default()
        })
    };
    ["first", "second"].map(case_named).to_vec()
}

/// Returns a test of [`PROJECT`] without namespace and class, whose name and fully qualified name are `name` and whose source is known.
fn one_test_named(name: &str) -> TestItem {
    TestItemFixture::default().create_with(TestItemOverrides {
        project_path: Override::Fixed(PathBuf::from(PROJECT)),
        target_framework: Override::Fixed(FRAMEWORK.to_owned()),
        identifier: Override::Fixed("the-one-test".to_owned()),
        namespace_name: Override::Fixed(None),
        class_name: Override::Fixed(None),
        method_name: Override::Fixed(None),
        name: Override::Fixed(name.to_owned()),
        fully_qualified_name: Override::Fixed(name.to_owned()),
        source: Override::Fixed(Some((PathBuf::from(SCORE_TESTS), 3))),
        traits: Override::Fixed(Vec::new()),
        ..TestItemOverrides::default()
    })
}

/// Returns a shell whose list shows, top to bottom, the rows of [`cases_with_long_texts`], which are a project, a namespace, a class, a method and the two
/// cases, and then [`PROJECT`] with one test whose names are as long as a state keeps a text. Returns the first of the cases and that test as well.
///
/// # Panics
///
/// Panics when the shell cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that needs it")]
fn shell_with_long_texts() -> (TestExplorerShell, TestItem, TestItem) {
    let cases = cases_with_long_texts();
    let fitting = one_test_named(&"é".repeat(LONGEST_TEXT));
    let shell = TestExplorerShell::with_tests(cases.iter().cloned().chain([fitting.clone()]).collect()).expect("the shell can be set up");
    shell.run(EXPAND_ALL, &[]);
    (shell, cases.into_iter().next().expect("there are two cases"), fitting)
}

/// Covers TESTEXP-130 and TESTEXP-112: a text of any length that a test program sends makes no state long, since a state cuts a text after 4,096 characters.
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

/// Covers TESTEXP-130 and TESTEXP-112: the name of a row that is longer than 4,096 characters, a group's as well as a test's, is given by its first 4,096
/// characters, and the field beside it says that it was cut. A name of exactly 4,096 characters is whole.
#[test]
fn tests_state_when_the_name_of_a_row_is_too_long_should_hold_its_beginning_and_say_that_it_was_cut() {
    // Arrange
    let (shell, _case, fitting) = shell_with_long_texts();

    // Act
    let rows = shell.rows();

    // Assert
    let shown: Vec<(String, String, Value)> =
        rows.iter().map(|row| (text_in(row, "kind"), text_in(row, "name"), row.get("isNameCut").cloned().unwrap_or_default())).collect();
    let cut = |kind: &str, start: &str| (kind.to_owned(), kept_of(&too_long(start)), json!(true));
    let expected = [
        cut("project", "Project"),
        cut("namespace", "Namespace"),
        cut("class", "Class"),
        cut("method", "Method"),
        cut("test", "first"),
        cut("test", "second"),
        ("project".to_owned(), "Shop.Tests (1)".to_owned(), json!(false)),
        ("test".to_owned(), fitting.name, json!(false)),
    ];
    assert!(shown == expected, "the kinds, the lengths of the names and whether they were cut: {:?}", shown.iter().map(lengths_of).collect::<Vec<_>>());
    assert!(longest_text_in(&Value::Array(rows)) <= LONGEST_TEXT);
}

/// Returns the kind of a row, the number of characters of its name and whether the name was cut, for a message that can be read.
fn lengths_of((kind, name, is_cut): &(String, String, Value)) -> (String, usize, Value) {
    (kind.clone(), name.chars().count(), is_cut.clone())
}

/// Covers TESTEXP-130 and TESTEXP-112: the fully qualified name, the project, the target framework and the file of a test are cut like its name, each with
/// a field beside it that says so. A group has none of these texts, so none of them was cut, and a text that fits is whole.
#[test]
fn tests_state_when_a_text_of_a_test_is_too_long_should_hold_its_beginning_and_say_that_it_was_cut() {
    // Arrange
    let (shell, case, fitting) = shell_with_long_texts();
    let file = case.source.as_ref().map_or_default(|(path, _)| path.to_string_lossy().into_owned());
    let whole = [case.name, case.fully_qualified_name, case.project_path.to_string_lossy().into_owned(), case.target_framework, file];

    // Act
    let rows = shell.rows();

    // Assert
    let (Some(class_row), Some(case_row), Some(fitting_row)) = (rows.get(2), rows.get(4), rows.get(7)) else { panic!("there are {} rows", rows.len()) };
    for ((field, cut_field), whole_text) in CUT_FIELDS.into_iter().zip(whole) {
        assert!(text_in(case_row, field) == kept_of(&whole_text), "{field} has {} characters", text_in(case_row, field).chars().count());
        assert_eq!(case_row.get(cut_field), Some(&json!(true)), "{cut_field}");
        assert_eq!(fitting_row.get(cut_field), Some(&json!(false)), "{cut_field} of a test whose texts fit");
    }
    assert_eq!(text_in(fitting_row, "fullyQualifiedName"), fitting.fully_qualified_name);
    assert_eq!(
        (PathBuf::from(text_in(fitting_row, "project")), PathBuf::from(text_in(fitting_row, "file"))),
        (PathBuf::from(PROJECT), PathBuf::from(SCORE_TESTS))
    );
    for (field, cut_field) in CUT_FIELDS.into_iter().skip(1) {
        assert_eq!((class_row.get(field), class_row.get(cut_field)), (Some(&Value::Null), Some(&json!(false))), "{field} of a group");
    }
}

/// Covers TESTEXP-130 and TESTEXP-112: the details give the name of a test or a group and the file of a test by their first 4,096 characters, and a field
/// beside each says that it was cut. Texts that fit are whole.
#[test]
fn window_state_when_the_details_show_long_names_should_hold_their_beginning_and_say_that_they_were_cut() {
    // Arrange
    let (shell, case, fitting) = shell_with_long_texts();
    let keys: Vec<String> = shell.rows().iter().map(|row| text_in(row, "key")).collect();
    let details_of = |position: usize| {
        let selected = shell.run(SELECT, &[("row", keys.get(position).map_or("", String::as_str))]);
        (selected, shell.window_state("details"))
    };

    // Act
    let [(class_selected, of_class), (case_selected, of_case), (fitting_selected, of_fitting)] = [2, 4, 7].map(details_of);

    // Assert
    assert_eq!([class_selected, case_selected, fitting_selected], [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed]);
    let name_of = |details: &Value| (text_in(details, "kind"), text_in(details, "name"), details.get("isNameCut").cloned());
    assert!(name_of(&of_class) == ("group".to_owned(), kept_of(&too_long("Class")), Some(json!(true))), "the details of the class");
    assert!(name_of(&of_case) == ("test".to_owned(), kept_of(&case.fully_qualified_name), Some(json!(true))), "the details of the case");
    assert_eq!(name_of(&of_fitting), ("test".to_owned(), fitting.fully_qualified_name, Some(json!(false))));
    let path = case.source.as_ref().map_or_default(|(file, _)| file.to_string_lossy().into_owned());
    let source = of_case.get("source").cloned().unwrap_or_default();
    assert!(text_in(&source, "file") == kept_of(&format!("{}.cs", too_long("File"))), "the name of the file");
    assert!(text_in(&source, "path") == kept_of(&path), "the path of the file");
    assert_eq!((source.get("isFileCut"), source.get("isPathCut"), source.get("text")), (Some(&json!(true)), Some(&json!(true)), Some(&json!("line 7"))));
    let fitting_source = of_fitting.get("source").cloned().unwrap_or_default();
    assert_eq!((fitting_source.get("isFileCut"), fitting_source.get("isPathCut")), (Some(&json!(false)), Some(&json!(false))));
    assert!(longest_text_in(&of_class).max(longest_text_in(&of_case)) <= LONGEST_TEXT);
}

/// Covers TESTEXP-130: with the window open, the rows on the screen and the details of a selected test with very long names hold no text of more than
/// 4,096 characters either.
#[test]
fn window_state_when_the_window_shows_a_test_with_very_long_names_should_hold_no_text_of_more_than_4096_characters() {
    // Arrange
    let (mut shell, _case, _fitting) = shell_with_long_texts();
    let window = shell.open_window();
    let key_of_the_case = shell.rows().get(4).map_or_default(|row| text_in(row, "key"));

    // Act
    let selected = shell.run(SELECT, &[("row", &key_of_the_case)]);
    window.run_until_parked();
    let state = shell.state(WINDOW_STATE);

    // Assert
    assert_eq!(selected, CommandOutcome::Completed);
    assert_eq!(state.pointer("/details/kind"), Some(&json!("test")), "the details show the case");
    assert!(state.get("rows").and_then(Value::as_array).is_some_and(|rows| !rows.is_empty()), "the window lists the rows on the screen");
    assert!(longest_text_in(&state) <= LONGEST_TEXT, "the window tells a text of {} characters", longest_text_in(&state));
}

/// Covers TESTEXP-110 and TESTEXP-130: a test whose fully qualified name the states had to cut is selected and run by the key of its row. What a state
/// holds of its name names no test: selecting by it fails and says so, and a run of it ends at once as one without tests.
#[test]
fn run_when_the_name_of_a_test_was_cut_in_the_states_should_run_the_test_that_the_key_of_its_row_names() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    let long_test = one_test_named(&"x".repeat(100_000));
    let tests: Vec<TestItem> = sample_tests().into_iter().chain([long_test.clone()]).collect();
    shell.open_solution_with(&tests);
    let is_cut = |row: &Value| row.get("isFullyQualifiedNameCut") == Some(&json!(true));
    let row = shell.rows().into_iter().find(is_cut).unwrap_or_default();
    let (key, cut_name) = (text_in(&row, "key"), text_in(&row, "fullyQualifiedName"));
    let state_of_the_test = |shown: &TestExplorerShell| shown.rows().iter().find(|listed| text_in(listed, "key") == key).map(|listed| text_in(listed, "state"));

    // Act
    let selected = shell.run(SELECT, &[("row", &key)]);
    let selected_keys: Vec<String> =
        shell.rows().iter().filter(|listed| listed.get("isSelected") == Some(&json!(true))).map(|listed| text_in(listed, "key")).collect();
    let selected_by_cut_name = shell.run(SELECT, &[("fullNames", &cut_name)]);
    let started = shell.run("test.run", &[("row", &key)]);
    let request = play_run(&shell, &tests, &[long_test.name.as_str()], TestOutcome::Passed);
    let (ending, state_after_the_run) = (shell.last_run("ending"), state_of_the_test(&shell));
    let started_by_cut_name = shell.run("test.run", &[("fullNames", &cut_name)]);
    let is_over = has_ended(&shell);

    // Assert
    assert_eq!(cut_name.chars().count(), LONGEST_TEXT, "the state holds the beginning of the name");
    assert_eq!((selected, selected_keys), (CommandOutcome::Completed, vec![key.clone()]));
    assert!(matches!(&selected_by_cut_name, CommandOutcome::Failed { message } if message.starts_with("The list shows no test named")), "a cut name was taken");
    assert!(matches!(started, CommandOutcome::Started { .. }) && matches!(started_by_cut_name, CommandOutcome::Started { .. }), "a run did not start");
    assert_eq!(run_request(&request).and_then(asked_identifiers), Some(vec![long_test.identifier]), "the run asks for the one test");
    assert_eq!((ending, state_after_the_run), (json!("finished"), Some("passed".to_owned())));
    assert!(is_over, "{}", shell.state(RUN_STATE));
    assert_eq!(shell.last_run("ending"), json!("noTests"), "what a state holds of a cut name names no test");
}
