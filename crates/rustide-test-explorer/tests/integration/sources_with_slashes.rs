//! Integration tests for the source of a test whose path hides another computer or a pipe in a name with slashes (TESTEXP-027, TESTEXP-051). Only Windows has
//! such paths. Whether a source would be opened is read from the state, and nothing is opened.

use std::path::PathBuf;

use rustide_test_explorer::fixtures::{TestItemFixture, TestItemOverrides};
use rustide_testkit::Override;
use serde_json::json;

use crate::test_explorer_shell::{EXPAND_ALL, PROJECT, TestExplorerShell};

/// Covers TESTEXP-027 and TESTEXP-051: a source that leads to another computer or a pipe is no link, whatever its path begins with. This fails: the path is
/// taken for one of this computer, and Go To Test opens `//server.invalid/share/ScoreTests.cs`.
#[test]
fn window_state_when_a_name_in_the_source_holds_the_path_of_a_server_should_have_no_link_to_it() {
    // Arrange
    let cases = [("On_a_server", r"\\?\C:\shop\//server.invalid/share/ScoreTests.cs"), ("A_pipe", r"\\?\C:\//./pipe/rustide-no-such-pipe")];
    let mut fixture = TestItemFixture::default();
    let tests = cases.map(|(name, file)| {
        fixture.create_with(TestItemOverrides {
            project_path: Override::Fixed(PathBuf::from(PROJECT)),
            target_framework: Override::Fixed("net11.0".to_owned()),
            fully_qualified_name: Override::Fixed(format!("Shop.Tests.HiddenTests.{name}")),
            namespace_name: Override::Fixed(Some("Shop.Tests".to_owned())),
            class_name: Override::Fixed(Some("HiddenTests".to_owned())),
            method_name: Override::Fixed(Some(name.to_owned())),
            name: Override::Fixed(name.to_owned()),
            source: Override::Fixed(Some((PathBuf::from(file), 5))),
            traits: Override::Fixed(Vec::new()),
            ..TestItemOverrides::default()
        })
    });
    let shell = TestExplorerShell::with_tests(tests.to_vec()).expect("the shell can be set up");
    shell.run(EXPAND_ALL, &[]);

    for (name, file) in cases {
        // Act
        shell.select(name, "only");
        let source = shell.window_state("details").pointer("/source").cloned().unwrap_or_default();

        // Assert
        assert_eq!((source.get("path"), source.get("isLink")), (Some(&json!(file)), Some(&json!(false))), "{name}");
    }
}
