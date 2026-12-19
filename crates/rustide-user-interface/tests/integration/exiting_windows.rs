//! Integration tests for windows that are on their way when Rustide exits (EXITING-002), and for what comes too late to be finished.

use std::time::Duration;

use gpui::TestAppContext;
use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, ExitProgress, FLOAT, exit_rustide};

use crate::{
    feature_dialogs::FeatureDialogs,
    file_command_shell::{EXPLORER, FileCommandShell},
    finishing_feature::{FinishingFeature, exit, pass, progress},
};

/// Covers EXITING-002: a floating window and a dialog that are only being opened when Rustide exits do not stay either, and the feature of the dialog hears
/// that nobody will see it.
#[test]
fn exit_rustide_when_windows_are_being_opened_should_leave_none() {
    for is_dialog in [false, true] {
        // Arrange
        let mut shell = FileCommandShell::new().expect("the shell can be set up");
        let _main = shell.open_window();
        let dialogs = shell.context.update(FeatureDialogs::register).expect("the command is new");
        let feature = FinishingFeature::register(&shell.context, "feature", Duration::from_secs(10)).expect("the name is new");
        let floating = CommandArguments::default().with("toolWindow", EXPLORER.as_str());

        // Act
        let was_opening = shell.context.update(|app| {
            let was_opening =
                if is_dialog { dialogs.open("Late", app).is_some() } else { CommandDispatcher::run(FLOAT, &floating, app) == CommandOutcome::Completed };
            exit_rustide(app);
            was_opening
        });
        shell.context.run_until_parked();

        // Assert
        assert!(was_opening, "a dialog: {is_dialog}");
        assert!(shell.context.windows().is_empty(), "a dialog: {is_dialog}: a window is left");
        assert_eq!(progress(&shell.context), ExitProgress::Finishing, "a dialog: {is_dialog}");
        feature.end(&shell.context, Ok(()));
        assert_eq!(progress(&shell.context), ExitProgress::Ended, "a dialog: {is_dialog}");
    }
}

/// What is registered while Rustide is exiting is too late: nobody waits for it, so Rustide still ends.
#[test]
fn register_exit_work_when_rustide_is_exiting_should_not_ask_for_it() {
    // Arrange
    let context = TestAppContext::single();
    let first = FinishingFeature::register(&context, "first", Duration::from_secs(10)).expect("the name is new");
    exit(&context);

    // Act
    let late = FinishingFeature::register(&context, "late", Duration::from_secs(10)).expect("the name is new");
    context.run_until_parked();
    first.end(&context, Ok(()));

    // Assert
    assert_eq!((late.begun_count(), progress(&context)), (0, ExitProgress::Ended));
}

/// Covers EXITING-011: files that are being saved have ten seconds, also when the user does not want to save the rest, and not more.
#[test]
fn exit_rustide_when_a_file_is_being_saved_should_wait_for_it_but_not_for_ever() {
    for is_written in [false, true] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let path = shell.open("slow.txt");
        shell.change(&path);
        let gate = shell.hold_saving(&path);
        shell.run("file.save", &[]);

        // Act
        exit(&shell.context);
        let at_once = progress(&shell.context);
        let mut gate = Some(gate);
        if is_written {
            drop(gate.take());
        } else {
            pass(&shell.context, 10);
        }
        shell.context.run_until_parked();

        // Assert
        assert_eq!((at_once, progress(&shell.context)), (ExitProgress::Finishing, ExitProgress::Ended), "written: {is_written}");
    }
}
