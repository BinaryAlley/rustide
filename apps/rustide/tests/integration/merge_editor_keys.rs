//! Integration tests for the keys of the merge editor, which are those of breakpoints and of the debugger elsewhere (MERGEEDITOR-036, MERGEEDITOR-050).

use std::{error::Error, fs};

use rustide_git::{ChangeKind, ChangeSection, ConflictKind, IndexStage};
use serde_json::{Value, json};

use crate::{
    edit_shell::Place,
    git_links::{GitLinkShell, changed},
};

/// The file in conflict, seen from the top folder of the repository.
const FILE: &str = "src/Clash.cs";

/// Opens the workbench with the merge editor of [`FILE`], and returns the path of the file with it.
///
/// # Errors
///
/// Returns why the workbench or the file could not be made.
fn merging() -> Result<(GitLinkShell, String), Box<dyn Error>> {
    let files = vec![changed(FILE, ChangeSection::Unmerged, ChangeKind::InConflict(ConflictKind::BothModified))];
    let git = GitLinkShell::with_repository(files, Vec::new())?;
    let path = git.shell.folder().join("src").join("Clash.cs");
    fs::create_dir_all(git.shell.folder().join("src"))?;
    // The field has a value, so that a program can pause there.
    fs::write(&path, "class Clash\n{\n    int one = 1;\n}\n")?;
    for (stage, name) in [(IndexStage::Common, "one"), (IndexStage::Ours, "ours"), (IndexStage::Theirs, "theirs")] {
        git.reader.answer_committed_file(stage.name(), FILE, Some(&format!("class Clash\n{{\n    int {name} = 1;\n}}\n")));
    }
    let path = path.to_string_lossy().into_owned();
    git.shell.run("git.merge-file", &[("path", &path)]);
    git.settle();
    Ok((git, path))
}

/// Returns the breakpoints and the debugging session.
fn debugging(git: &GitLinkShell) -> [Value; 2] {
    ["debug.breakpoints", "debug.session"].map(|state| git.shell.state(state))
}

/// Covers MERGEEDITOR-036 and MERGEEDITOR-050: in the merge editor F9, F10 and F11 go to a conflict and take its sides, and the debugger hears nothing of it.
#[test]
fn press_when_the_merge_editor_has_the_focus_should_not_reach_the_debugger() {
    // Arrange
    let (mut git, _) = merging().expect("the merge editor opens");
    git.shell.run("git.merge-focus-result", &[]);
    let before = debugging(&git);

    // Act
    for key in ["f8", "f9", "shift-f9", "f10", "f11"] {
        git.shell.press(key);
    }
    let told = git.shell.state("git.merge-editor");

    // Assert
    assert_eq!(told["blocks"][0]["taken"], json!(["incoming", "current"]), "{told}");
    assert_eq!(told["currentBlock"], json!(1), "{told}");
    assert_eq!(debugging(&git), before);
}

/// Covers MERGEEDITOR-050: with a merge editor open, F9 goes on setting breakpoints in the text editor.
#[test]
fn press_when_a_text_editor_has_the_focus_should_set_a_breakpoint() {
    // Arrange
    let (mut git, path) = merging().expect("the merge editor opens");
    let merge = git.shell.state("git.merge-editor");
    git.shell.run("file.open-file", &[("path", &path)]);
    git.shell.focus(Place::Document);
    let before = debugging(&git);

    // Act
    git.shell.press("f9");

    // Assert
    assert!(merge["blockCount"] == json!(1), "{merge}");
    assert_ne!(debugging(&git), before);
}
