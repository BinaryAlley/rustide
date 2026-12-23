//! Integration tests for Go To Test on a test whose source a hostile or broken test project names (TESTEXP-027, AGENTS.md rules 30 and 40): a line that
//! is none, and a file that is not written with its whole path.

use std::path::PathBuf;

use rustide_commands::CommandOutcome;
use rustide_test_explorer::{
    TestItem,
    fixtures::{TestItemFixture, TestItemOverrides},
};
use rustide_testkit::Override;

use crate::test_explorer_shell::{EXPAND_ALL, GO_TO_TEST, PROJECT, SCORE_TESTS, TestExplorerShell};

/// Returns a test of the class `HostileTests` of [`PROJECT`] that the list names `name`, whose source is said to be the line `line` of the file `file`.
fn test_at(fixture: &mut TestItemFixture, name: &str, file: &str, line: u32) -> TestItem {
    fixture.create_with(TestItemOverrides {
        project_path: Override::Fixed(PathBuf::from(PROJECT)),
        target_framework: Override::Fixed("net11.0".to_owned()),
        fully_qualified_name: Override::Fixed(format!("Shop.Tests.HostileTests.{name}")),
        namespace_name: Override::Fixed(Some("Shop.Tests".to_owned())),
        class_name: Override::Fixed(Some("HostileTests".to_owned())),
        method_name: Override::Fixed(Some(name.to_owned())),
        name: Override::Fixed(name.to_owned()),
        source: Override::Fixed(Some((PathBuf::from(file), line))),
        traits: Override::Fixed(Vec::new()),
        ..TestItemOverrides::default()
    })
}

/// Covers TESTEXP-027 and AGENTS.md rule 30: a line that no file has, 0 or the largest number there is, does not stop Go To Test from answering: it opens
/// the file of the test or says in a sentence why not, and it opens no other file.
#[test]
fn go_to_test_when_the_line_of_the_source_is_none_should_open_the_file_or_say_why_not() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let cases = [("At_line_zero", 0), ("At_the_largest_line", u32::MAX)];
    let tests = cases.map(|(name, line)| test_at(&mut fixture, name, SCORE_TESTS, line)).to_vec();
    let shell = TestExplorerShell::with_tests(tests).expect("the shell can be set up");
    shell.run(EXPAND_ALL, &[]);

    for (name, _) in cases {
        // Act
        let outcome = shell.run_on(GO_TO_TEST, name);

        // Assert
        let opened = shell.active_document().map(|(path, _)| path);
        let has_opened_the_file = outcome == CommandOutcome::Completed && opened == Some(PathBuf::from(SCORE_TESTS));
        let has_said_why_not = matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()) && opened.is_none();
        assert!(has_opened_the_file || has_said_why_not, "case: {name}: {outcome:?} with {opened:?} open");
    }
}

/// Covers TESTEXP-027 and AGENTS.md rule 30: a source that is not written with its whole path names no file that could be opened, so Go To Test fails with
/// a sentence and opens nothing, whatever folder Rustide happens to run in.
#[test]
fn go_to_test_when_the_file_of_the_source_is_not_written_with_its_whole_path_should_fail_and_open_nothing() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let cases =
        [("Without_a_folder", "ScoreTests.cs"), ("In_a_folder", "Shop.Tests/ScoreTests.cs"), ("A_folder_up", "../ScoreTests.cs"), ("Without_a_name", "")];
    let tests = cases.map(|(name, file)| test_at(&mut fixture, name, file, 5)).to_vec();
    let shell = TestExplorerShell::with_tests(tests).expect("the shell can be set up");
    shell.run(EXPAND_ALL, &[]);

    for (name, file) in cases {
        // Act
        let outcome = shell.run_on(GO_TO_TEST, name);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "case: {name}, {file:?}: {outcome:?}");
        assert_eq!(shell.active_document(), None, "case: {name}: a file was opened");
    }
}
