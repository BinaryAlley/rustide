//! Integration tests for Go To Test while the open solution lies on another computer (TESTEXP-027): its sources open, and nothing else of that computer does.
//! The computers cannot exist, and the shell's documents read nothing, so no file is looked for. Only Windows has paths that name a computer.

use std::path::{Path, PathBuf};

use rustide_commands::CommandOutcome;
use rustide_test_explorer::{
    TestItem,
    fixtures::{TestItemFixture, TestItemOverrides},
};
use rustide_testkit::Override;
use rustide_workspace::{SolutionFile, SolutionLoad, SolutionLoadEvent};
use serde_json::json;

use crate::test_explorer_shell::{EXPAND_ALL, GO_TO_TEST, PROJECT, TestExplorerShell};

/// Returns a test of [`PROJECT`] that the list names `name`, whose source is said to be line 5 of the file `file`.
fn test_at(fixture: &mut TestItemFixture, name: &str, file: &str) -> TestItem {
    fixture.create_with(TestItemOverrides {
        project_path: Override::Fixed(PathBuf::from(PROJECT)),
        target_framework: Override::Fixed("net11.0".to_owned()),
        fully_qualified_name: Override::Fixed(format!("Shop.Tests.SharedTests.{name}")),
        namespace_name: Override::Fixed(Some("Shop.Tests".to_owned())),
        class_name: Override::Fixed(Some("SharedTests".to_owned())),
        method_name: Override::Fixed(Some(name.to_owned())),
        name: Override::Fixed(name.to_owned()),
        source: Override::Fixed(Some((PathBuf::from(file), 5))),
        traits: Override::Fixed(Vec::new()),
        ..TestItemOverrides::default()
    })
}

/// Opens the empty solution at `path` as a person does. Nothing is read from disk.
///
/// # Panics
///
/// Panics when the solution cannot be made, which makes the test fail.
#[expect(clippy::expect_used, reason = "a solution that cannot be opened must fail the test that needs it")]
fn open_empty_solution(shell: &TestExplorerShell, path: &str) {
    let solution = SolutionFile::parse(Path::new(path), "<Solution />").expect("the text is a solution");
    let (sender, events) = async_channel::unbounded();
    for event in [SolutionLoadEvent::SolutionRead(solution), SolutionLoadEvent::Finished] {
        sender.try_send(event).expect("the channel is open");
    }
    shell.context.update(|app| shell.solution.update(app, |service, context| service.open_load(SolutionLoad::with_events(events), context)));
    shell.context.run_until_parked();
}

/// Covers TESTEXP-027 and TESTEXP-051: with a solution on another computer, the sources in the solution's folder open and have a link in the details. A file
/// in another folder of that computer, one on yet another computer and a reserved name do not. With a solution on this computer none of them does.
#[test]
fn go_to_test_when_the_solution_is_on_another_computer_should_open_the_files_in_its_folder_only() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let cases = [
        ("In_the_folder", r"\\server.invalid\work\Shop\Tests\ScoreTests.cs", true),
        ("Back_in_the_folder", r"\\server.invalid\work\Shop\Tests\..\ScoreTests.cs", true),
        ("Beside_the_folder", r"\\server.invalid\work\Other\ScoreTests.cs", false),
        ("Out_of_the_folder", r"\\server.invalid\work\Shop\..\Other\ScoreTests.cs", false),
        ("On_another_server", r"\\other.invalid\work\Shop\ScoreTests.cs", false),
        ("In_a_device", r"\\server.invalid\work\Shop\NUL.cs", false),
    ];
    for (solution, is_shared) in [(r"\\server.invalid\work\Shop\Shop.slnx", true), (r"C:\work\Shop\Shop.slnx", false)] {
        let shell = TestExplorerShell::new().expect("the shell can be set up");
        open_empty_solution(&shell, solution);
        shell.find(cases.map(|(name, file, _)| test_at(&mut fixture, name, file)).to_vec());
        shell.run(EXPAND_ALL, &[]);

        for (name, _, is_in_the_folder) in cases {
            // Act
            shell.select(name, "only");
            let is_link = shell.window_state("details").pointer("/source/isLink").cloned();
            let outcome = shell.run(GO_TO_TEST, &[]);

            // Assert
            let expected = is_shared && is_in_the_folder;
            assert_eq!(is_link, Some(json!(expected)), "{name} with {solution}");
            assert_eq!(outcome == CommandOutcome::Completed, expected, "{name} with {solution}: {outcome:?}");
        }
        assert_eq!(shell.active_document().is_some(), is_shared, "{solution}");
    }
}
