//! What a command does that names the block at the caret before anybody has looked for it, and that a command that replaces knows no tool window.

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;

use crate::{
    find_shell::{FIND_NEXT, FindShell, SEARCH, refusal, value_at},
    replace_shell::{REPLACE_ALL, REPLACE_NEXT},
};

/// Returns a shell without the window Find and Replace, in which a file with two paragraphs is open, and that file.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn with_two_paragraphs() -> Result<(FindShell, SolutionOnDisk), String> {
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/notes.txt", "Total 1\n\nSum 2\nTotal 3\n");
    files.add_project("App", &["Shop/App/notes.txt"]);
    let shell = FindShell::new(&files)?;
    shell.open(&path);
    Ok((shell, files))
}

/// Covers FINDFILES-087: nobody looks for the blocks while nobody needs them, so the first command that names one is refused. That is enough for the next one
/// to find it, also without the window.
#[test]
fn find_next_when_the_block_was_asked_for_before_should_look_in_it() {
    // Arrange
    let (shell, _files) = with_two_paragraphs().expect("the shell can be set up");
    let find = || shell.run(FIND_NEXT, &[("text", "Total"), ("lookIn", "current-document"), ("documentPart", "current-block")]);

    // Act
    let outcomes = [find(), find(), find()];

    // Assert
    assert!(refusal(&outcomes[0]).is_some_and(|reason| reason.contains("Try again in a moment")), "{outcomes:?}");
    assert!(outcomes.iter().skip(1).all(|outcome| matches!(outcome, CommandOutcome::Started { .. })), "{outcomes:?}");
    assert_eq!(value_at(&shell.state(SEARCH), "/step/line"), 1, "the only match in the first paragraph");
}

/// Covers FINDFILES-087 and QUICKFIND-036: the text of a tool window can be listed, but nothing replaces in it.
#[test]
fn replace_all_when_a_tool_window_is_named_should_refuse() {
    for command in [REPLACE_ALL, REPLACE_NEXT] {
        // Arrange
        let (shell, _files) = with_two_paragraphs().expect("the shell can be set up");

        // Act
        let outcome = shell.run(command, &[("text", "Total"), ("newText", "Sum"), ("lookIn", "current-document"), ("toolWindow", "output")]);

        // Assert
        assert!(refusal(&outcome).is_some_and(|reason| reason.contains("toolWindow")), "{command}: {outcome:?}");
    }
}
