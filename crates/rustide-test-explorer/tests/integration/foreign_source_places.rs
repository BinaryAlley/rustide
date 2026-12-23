//! Integration tests for Go To Test on a test whose source is said to be on another computer or a device (TESTEXP-027 and TESTEXP-130): the path is a word of
//! the test program, and no such word may make Rustide touch what is behind it. Only Windows has paths that name a computer, so the tests are there only.

use std::path::PathBuf;

use rustide_commands::CommandOutcome;
use rustide_test_explorer::{
    TestItem,
    fixtures::{TestItemFixture, TestItemOverrides},
};
use rustide_testkit::Override;

use crate::test_explorer_shell::{EXPAND_ALL, GO_TO_TEST, PROJECT, TestExplorerShell};

/// Returns a test of [`PROJECT`] that the list names `name`, whose source is said to be line 5 of the file `file`.
fn test_at(fixture: &mut TestItemFixture, name: &str, file: &str) -> TestItem {
    fixture.create_with(TestItemOverrides {
        project_path: Override::Fixed(PathBuf::from(PROJECT)),
        target_framework: Override::Fixed("net11.0".to_owned()),
        fully_qualified_name: Override::Fixed(format!("Shop.Tests.ForeignTests.{name}")),
        namespace_name: Override::Fixed(Some("Shop.Tests".to_owned())),
        class_name: Override::Fixed(Some("ForeignTests".to_owned())),
        method_name: Override::Fixed(Some(name.to_owned())),
        name: Override::Fixed(name.to_owned()),
        source: Override::Fixed(Some((PathBuf::from(file), 5))),
        traits: Override::Fixed(Vec::new()),
        ..TestItemOverrides::default()
    })
}

/// Covers TESTEXP-027 and TESTEXP-130: Go To Test on a source on another computer, a pipe or a device fails with a sentence and opens nothing. This fails:
/// Go To Test opens every whole path that the test program names, so a click makes Rustide ask another computer, which learns who asks.
#[test]
fn go_to_test_when_the_source_is_on_another_computer_or_a_device_should_fail_and_open_nothing() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let cases = [
        ("On_a_server", r"\\server.invalid\share\ScoreTests.cs"),
        ("On_a_server_with_slashes", "//server.invalid/share/ScoreTests.cs"),
        ("On_a_verbatim_server", r"\\?\UNC\server.invalid\share\ScoreTests.cs"),
        ("On_a_server_behind_a_device", r"\\.\UNC\server.invalid\share\ScoreTests.cs"),
        ("A_pipe", r"\\.\pipe\rustide-no-such-pipe"),
        ("A_volume", r"\\?\GLOBALROOT\Device\Null"),
    ];
    let tests = cases.map(|(name, file)| test_at(&mut fixture, name, file)).to_vec();
    let shell = TestExplorerShell::with_tests(tests).expect("the shell can be set up");
    shell.run(EXPAND_ALL, &[]);

    // Act
    let outcomes = cases.map(|(name, _)| (name, shell.run_on(GO_TO_TEST, name), shell.active_document()));

    // Assert
    let is_refused = |outcome: &CommandOutcome| matches!(outcome, CommandOutcome::Failed { message } if !message.is_empty());
    let opened: Vec<&str> = outcomes.iter().filter(|(_, outcome, _)| !is_refused(outcome)).map(|(name, ..)| *name).collect();
    assert_eq!(opened, Vec::<&str>::new(), "these were opened");
    assert!(outcomes.iter().all(|(_, _, document)| document.is_none()), "{outcomes:?}");
}
