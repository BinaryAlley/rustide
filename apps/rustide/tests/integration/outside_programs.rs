//! Integration tests for programs that change a file at an awkward moment or in a place that agents may not use (specs/shell/changes-outside.md, OUTSIDE-042
//! and OUTSIDE-104).

use rustide_commands::{CommandArguments, CommandId};
use rustide_user_interface::{CommandDispatcher, follow_changed_files, main_document_well};

use crate::saving_shell::{FIRST, OPENED, OUTSIDE, SavingShell, Seen, THEIRS, THEIRS_AGAIN, Way, mine};

/// How many steps of the work in the background are tried at most as the moment of the change. All of what is tested is over before.
const MOST_STEPS: usize = 40;

/// Begins to run the command `id` with the arguments `pairs` as a person, and lets only `steps` steps happen of what it started.
fn begin(shell: &SavingShell, steps: usize, id: &'static str, pairs: &[(&str, &str)]) {
    let arguments = pairs.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
    shell.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
    for _ in 0..steps {
        shell.context.executor().tick();
    }
}

/// Covers OUTSIDE-042: whenever another program writes the file while it is being saved, its version is not lost: Rustide has looked right before it writes.
/// Nothing half written stays behind.
#[test]
fn save_when_another_program_writes_the_file_meanwhile_should_never_replace_its_version() {
    let mut wrong = Vec::new();
    let mut is_over = false;
    for steps in 0..MOST_STEPS {
        if is_over {
            break;
        }
        // Arrange
        let shell = SavingShell::new(Way::Save).expect("the workbench opens");
        shell.open_and_type(FIRST);
        let files_before: Vec<_> = shell.everything_on_disk().into_keys().collect();

        // Act
        begin(&shell, steps, "file.save", &[]);
        is_over = shell.seen(FIRST) == Seen::saved(&mine());
        shell.write(FIRST, THEIRS);
        shell.settle();

        let seen = shell.seen(FIRST);
        let files_after: Vec<_> = shell.everything_on_disk().into_keys().collect();
        if seen.on_disk.as_deref() != Some(THEIRS.as_bytes()) || seen.text != Some(mine()) || files_after != files_before {
            wrong.push(format!("written after {steps} steps: {seen:?}, files: {files_after:?}"));
        }
    }

    // Assert
    assert!(is_over, "not every moment was tried");
    assert!(wrong.is_empty(), "the other version is gone, or something was left behind:\n{}", wrong.join("\n"));
}

/// Covers OUTSIDE-026 and OUTSIDE-011: a change that comes while the file is being opened is followed as every other, however far the opening is.
#[test]
fn follow_changed_files_when_the_file_is_being_opened_should_show_the_new_version() {
    let mut wrong = Vec::new();
    let mut is_over = false;
    for steps in 0..MOST_STEPS {
        if is_over {
            break;
        }
        // Arrange
        let shell = SavingShell::new(Way::Save).expect("the workbench opens");
        let path = shell.path(FIRST);
        begin(&shell, steps, "file.open-file", &[("path", &path.to_string_lossy())]);
        is_over = shell.seen(FIRST) == Seen::saved(OPENED);

        // Act
        shell.write(FIRST, THEIRS);
        shell.context.update(|app| {
            let documents = main_document_well(app).expect("there are documents");
            follow_changed_files(&documents, &[path], app);
        });
        shell.settle();

        let seen = shell.seen(FIRST);
        if seen != Seen::saved(THEIRS) {
            wrong.push(format!("changed after {steps} steps: {seen:?}"));
        }
    }

    // Assert
    assert!(is_over, "not every moment was tried");
    assert!(wrong.is_empty(), "the document shows an old version:\n{}", wrong.join("\n"));
}

/// Covers OUTSIDE-104: that no agent may use a file changes nothing for the user: what another program, such as an agent's own editor, writes there is followed
/// and is asked about.
#[test]
fn follow_and_save_when_no_agent_may_use_the_file_should_be_as_for_every_file() {
    // Arrange
    let shell = SavingShell::new(Way::Save).expect("the workbench opens");
    shell.open_file(OUTSIDE);
    shell.write(OUTSIDE, THEIRS);

    // Act
    let asked_at_once = shell.follow(&[OUTSIDE]);
    let followed = shell.seen(OUTSIDE);
    shell.open_and_type(OUTSIDE);
    shell.write(OUTSIDE, THEIRS_AGAIN);
    let asked = shell.save_by(Way::Save);

    // Assert
    assert_eq!((asked_at_once, followed), (None, Seen::saved(THEIRS)));
    assert!(asked.as_ref().is_some_and(|question| question.is_about_saving_over(&[OUTSIDE])), "asked: {asked:?}");
    assert_eq!(shell.seen(OUTSIDE).on_disk.as_deref(), Some(THEIRS_AGAIN.as_bytes()));
}
