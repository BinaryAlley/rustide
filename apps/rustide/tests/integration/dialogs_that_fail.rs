//! Integration tests for the operating system's dialogs when they cannot be opened, as on a Linux desktop that has none for programs (FINDFILES-085, AGENTS.md
//! rule 30). What the tests had to settle: the fixture `fail_path_dialogs` of `rustide-user-interface` makes every dialog for a file or a folder fail from then
//! on with the given reason.

use rustide_user_interface::{StatusMessage, fail_path_dialogs};

use crate::edit_shell::EditShell;

/// Why the dialogs fail.
const REASON: &str = "no portal answers on this desktop";

/// Covers FINDFILES-085: the status bar says that the dialog could not be opened and why, for "..." of Find in Files and for both commands of File > Open.
/// Nothing else changes, and the command can be tried again.
#[test]
fn run_when_the_dialog_cannot_be_opened_should_say_so_and_why() {
    for command in ["find-in-files.choose-folders", "file.open-file", "file.open-project-solution"] {
        // Arrange
        let shell = EditShell::new().expect("the workbench opens");
        shell.open("Notes.txt", "the document\n").expect("the file opens");
        shell.settle();
        shell.context.update(|app| fail_path_dialogs(app, REASON));
        let everything = || ["shell.documents", "solution-explorer.tree", "find-in-files.search"].map(|state| shell.state(state));
        let before = everything();

        for press in 1..=2 {
            shell.context.update(|app| StatusMessage::set(app, StatusMessage::READY));

            // Act
            shell.run(command, &[]);
            shell.settle();

            // Assert
            let status = shell.context.read(StatusMessage::text).to_string();
            assert!(status.contains(REASON) && status.trim() != REASON, "{command}, press {press}: {status:?}");
            assert!(!shell.context.did_prompt_for_paths(), "{command}, press {press}");
            assert_eq!(everything(), before, "{command}, press {press}");
        }
    }
}
