//! Integration tests for [`FileRename`]: a change of several files that renames one of them too, with its undo and redo (specs/editor/rename.md, RENAME-021,
//! RENAME-022, RENAME-032, RENAME-034 and RENAME-037; specs/shell/undo-redo.md, UNDOREDO-050 to UNDOREDO-052 and UNDOREDO-057;
//! specs/solution-explorer/file-operations.md, FILEOP-075, FILEOP-076, FILEOP-078, FILEOP-191 to FILEOP-193, FILEOP-211 and FILEOP-212).

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::FileEdits;
use rustide_testkit::link_folder;
use rustide_text::{TextSnapshot, TextVersion};
use rustide_user_interface::{
    AgentFolders, CHANGE_CLOSED_FILES, FileChangesError, FileRename, FileRenameError, FilesInChange, FolderPlace, LanguageHost, OUTSIDE_REFUSAL,
    RENAME_AND_MOVE_FILES, RenamedFiles, UndoDirection,
    fixtures::{expect_other_threads, switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
    permission_refusal,
};
use rustide_workspace::{NewItemNameError, fixtures::FakeLanguageHost};

use crate::global_shell::{GlobalShell, StartedChange};

/// The text of each file at first.
const BEFORE: &str = "old text";

/// The text of each file after the change.
const AFTER: &str = "new text";

/// What the change is called.
const RENAME: &str = "Rename 'old' to 'new'";

/// Takes the last global action back.
const UNDO_GLOBAL: &str = "edit.undo-last-global-action";

/// Makes the global action again that was taken back last.
const REDO_GLOBAL: &str = "edit.redo-last-global-action";

/// How many steps of the work are looked at before a test gives up.
const MOST_STEPS: usize = 300;

/// Returns the shell with the files `old.txt` and `b.txt`, of which the first is open when `is_open` says so.
///
/// # Panics
///
/// Panics when it cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test")]
fn shell(is_open: bool) -> GlobalShell {
    let shell = GlobalShell::new(&[("old.txt", BEFORE), ("b.txt", BEFORE)]).expect("the shell can be set up");
    if is_open {
        shell.open("old.txt");
    }
    shell
}

/// Returns what changes both files of `shell`.
fn edits(shell: &GlobalShell) -> Vec<FileEdits> {
    ["old.txt", "b.txt"].map(|name| shell.edits_of(name, ("old", "new"))).into()
}

/// Returns the rename of the file `from` of `shell` to `to`.
fn rename(shell: &GlobalShell, from: &str, to: &str) -> FileRename {
    FileRename::new(shell.path(from), shell.path(to))
}

/// Changes both files of `shell` and renames `old.txt` to `new.txt`, to the end.
fn change(shell: &GlobalShell) -> Result<(), FileChangesError> {
    shell.change_files_and_rename(RENAME, edits(shell), rename(shell, "old.txt", "new.txt"))
}

/// Starts what [`change`] does, on behalf of `origin`.
fn start(shell: &GlobalShell, origin: CommandOrigin) -> StartedChange {
    shell.start_renaming_for(origin, RENAME, edits(shell), rename(shell, "old.txt", "new.txt"))
}

/// Returns the names in the folder of `shell`, sorted.
fn names(shell: &GlobalShell) -> Vec<String> {
    let entries = fs::read_dir(shell.path("")).into_iter().flatten().filter_map(Result::ok);
    let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort_unstable();
    names
}

/// Checks that nothing of the change is in `shell`, and that `old.txt` is open when `is_open` says so.
#[track_caller]
fn assert_unchanged(shell: &GlobalShell, is_open: bool, case: &str) {
    assert_eq!(shell.texts(["old.txt", "b.txt"]), [BEFORE; 2], "{case}");
    assert_eq!([shell.on_disk("old.txt"), shell.on_disk("b.txt")], [BEFORE; 2], "{case}");
    assert_eq!(shell.entry("old.txt").is_some(), is_open, "{case}");
    assert!(shell.entry("new.txt").is_none(), "{case}");
}

/// Checks that all of the change is in `shell`, whose `new.txt` is open when `is_open` says so.
#[track_caller]
fn assert_changed(shell: &GlobalShell, is_open: bool, case: &str) {
    assert_eq!(shell.texts(["new.txt", "b.txt"]), [AFTER; 2], "{case}");
    assert_eq!(names(shell), ["b.txt", "new.txt"], "{case}");
    assert_eq!((shell.entry("new.txt").is_some(), shell.entry("old.txt").is_some()), (is_open, false), "{case}");
}

/// Lets an agent with the number 7 work in the folder of `shell` with the permissions `permitted`, and returns it.
fn agent(shell: &GlobalShell, permitted: &[&'static str]) -> CommandOrigin {
    agent_in(shell, "", permitted)
}

/// Does what [`agent`] does for an agent that may use the folder `folder` of `shell` only.
fn agent_in(shell: &GlobalShell, folder: &str, permitted: &[&'static str]) -> CommandOrigin {
    let connection = AgentConnectionId::new(7);
    shell.context.update(|app| {
        AgentFolders::give(app, connection, vec![FolderPlace::new(shell.path(folder)).follow()]);
        switch_mcp(app, true);
        switch_agent_permissions_on(app, permitted);
    });
    CommandOrigin::Agent(Some(connection))
}

/// Covers RENAME-021, RENAME-037 and FILEOP-078: an open document goes along with its unsaved edits, its steps and its place among the tabs, and is not saved.
#[test]
fn change_files_and_rename_when_the_file_is_open_should_take_its_document_along() {
    // Arrange
    let shell = shell(false);
    shell.open("old.txt");
    shell.open("b.txt");
    shell.type_at_start("old.txt", "typed ");

    // Act
    let outcome = change(&shell);

    // Assert
    assert_eq!((outcome, shell.texts(["new.txt", "b.txt"])), (Ok(()), ["typed new text", AFTER].map(str::to_owned)));
    assert_eq!((names(&shell), shell.on_disk("new.txt")), (["b.txt", "new.txt"].map(str::to_owned).to_vec(), BEFORE.to_owned()));
    assert_eq!((shell.open_names(), shell.active_name().as_deref()), (["b.txt", "new.txt"].map(str::to_owned).to_vec(), Some("b.txt")));
    let entry = shell.entry("new.txt").expect("the document is open");
    assert_eq!(shell.context.read(|app| (entry.is_dirty(app), entry.step_count(UndoDirection::Undo, app))), (true, 2));
}

/// Covers RENAME-022, UNDOREDO-048 and UNDOREDO-052: one undo takes the texts and the name back, and one redo makes both again, however often.
#[test]
fn change_files_and_rename_when_undone_and_redone_should_go_through_texts_and_name() {
    for (is_open, undo, redo) in [(true, "edit.undo", "edit.redo"), (true, UNDO_GLOBAL, REDO_GLOBAL), (false, UNDO_GLOBAL, REDO_GLOBAL)] {
        // Arrange
        let shell = shell(is_open);

        // Act
        let outcome = change(&shell);

        // Assert
        assert_eq!(outcome, Ok(()));
        assert_changed(&shell, is_open, undo);
        for round in ["first", "second"] {
            shell.run(undo, &[]);
            assert_unchanged(&shell, is_open, &format!("{round} {undo}: {}", shell.status()));
            assert_eq!(names(&shell), ["b.txt", "old.txt"], "{round} {undo}");
            shell.run(redo, &[]);
            assert_changed(&shell, is_open, &format!("{round} {redo}: {}", shell.status()));
        }
    }
}

/// Covers RENAME-022: when the document of the renamed file alone changes, the change is an action with the name in it all the same.
#[test]
fn change_files_and_rename_when_one_document_changes_should_be_undone_with_the_name() {
    // Arrange
    let shell = shell(true);
    let files = vec![shell.edits_of("old.txt", ("old", "new"))];

    // Act
    let outcome = shell.change_files_and_rename(RENAME, files, rename(&shell, "old.txt", "new.txt"));

    // Assert
    assert_eq!((outcome, shell.texts(["new.txt"])), (Ok(()), [AFTER.to_owned()]));
    shell.run("edit.undo", &[]);
    assert_unchanged(&shell, true, "after undo");
}

/// Covers RENAME-037, FILEOP-074 and FILEOP-075: each thing that is in the way is told by an error of its own, and nothing is changed.
#[test]
fn change_files_and_rename_when_something_is_in_the_way_should_say_what_and_change_nothing() {
    let shell = shell(true);
    fs::write(shell.path("taken.txt"), "theirs").expect("the file can be written");
    fs::create_dir_all(shell.path("folder.txt")).expect("the folder can be made");
    let taken = |name: &str| FileRenameError::AlreadyExists { path: shell.path(name) };
    let bad = |name: &str, error| FileRenameError::Name { name: name.to_owned(), error };
    let cases = [
        ("old.txt", "taken.txt", taken("taken.txt")),
        ("old.txt", "folder.txt", taken("folder.txt")),
        ("old.txt", "Con.txt", bad("Con.txt", NewItemNameError::Reserved)),
        ("old.txt", "new?.txt", bad("new?.txt", NewItemNameError::ForbiddenCharacter { character: '?' })),
        ("gone.txt", "new.txt", FileRenameError::Missing { path: shell.path("gone.txt") }),
        ("folder.txt", "new.txt", FileRenameError::NoFile { path: shell.path("folder.txt") }),
        ("old.txt", "folder.txt/new.txt", FileRenameError::OtherFolder { path: shell.path("folder.txt/new.txt") }),
    ];
    for (from, to, expected) in cases {
        // Act
        let outcome = shell.change_files_and_rename(RENAME, edits(&shell), rename(&shell, from, to));

        // Assert
        assert_eq!(outcome, Err(FileChangesError::Rename(expected)), "case: {from} to {to}");
        assert_unchanged(&shell, true, to);
        assert_eq!(shell.on_disk("taken.txt"), "theirs", "case: {from} to {to}");
        assert_eq!(shell.global_enabled(), (false, false), "case: {from} to {to}");
    }
}

/// Covers RENAME-037: a document whose editor cannot give it another name, and one that has the new name although its file is gone, stop the change.
#[test]
fn change_files_and_rename_when_a_document_is_in_the_way_should_change_nothing() {
    let reason_of = |outcome: Result<(), FileChangesError>| match outcome {
        Err(FileChangesError::Rename(FileRenameError::Document { reason, .. })) => reason,
        other => panic!("unexpected outcome: {other:?}"),
    };
    // Arrange
    let shell = GlobalShell::new(&[("old.txt", BEFORE), ("staying.txt", BEFORE), ("gone.txt", BEFORE)]).expect("the shell can be set up");
    for name in ["old.txt", "staying.txt", "gone.txt"] {
        shell.open(name);
    }
    fs::remove_file(shell.path("gone.txt")).expect("the file can be removed");

    // Act
    let staying = shell.change_files_and_rename(RENAME, Vec::new(), rename(&shell, "staying.txt", "new.txt"));
    let taken = shell.change_files_and_rename(RENAME, Vec::new(), rename(&shell, "old.txt", "gone.txt"));

    // Assert
    assert_eq!([reason_of(staying), reason_of(taken)], ["is open in an editor that cannot give it another name", "is open in another tab"]);
    assert_eq!(names(&shell), ["old.txt", "staying.txt"]);
}

/// Covers RENAME-037: a rename without any text to change is an action too, and one to the name that the file has does nothing.
#[test]
fn change_files_and_rename_when_no_text_changes_should_rename_only() {
    // Arrange
    let shell = shell(false);

    // Act
    let same = shell.change_files_and_rename(RENAME, Vec::new(), rename(&shell, "old.txt", "old.txt"));
    let is_undone_after_same = shell.global_enabled().0;
    let other = shell.change_files_and_rename(RENAME, Vec::new(), rename(&shell, "old.txt", "new.txt"));

    // Assert
    assert_eq!((same, is_undone_after_same, other), (Ok(()), false, Ok(())));
    assert_eq!((names(&shell), shell.on_disk("new.txt")), (["b.txt", "new.txt"].map(str::to_owned).to_vec(), BEFORE.to_owned()));
    shell.run(UNDO_GLOBAL, &[]);
    assert_unchanged(&shell, false, "after undo");
}

/// Covers UNDOREDO-050 and RENAME-034: when a document was edited since, undo asks, and the answer that takes the name back needs the permission of an agent.
#[test]
fn undo_when_the_document_was_edited_since_should_ask_and_need_the_permission() {
    // Arrange
    let shell = shell(true);
    assert_eq!(change(&shell), Ok(()));
    shell.type_at_start("new.txt", "typed ");
    shell.context.run_until_parked();

    // Act
    shell.run(UNDO_GLOBAL, &[]);
    let kind = shell.state_at("shell.question", "/kind");
    shell.answer("all-files");

    // Assert
    assert_eq!(kind, "edit.take-steps-in-closed-files-with-rename");
    assert_unchanged(&shell, true, "after the answer");
}

/// Covers RENAME-037: what can be known of a new name before is told by the same check that the change makes.
#[test]
fn check_when_asked_before_should_say_what_the_disk_says() {
    // Arrange
    let shell = shell(false);

    // Act
    let (free, taken) = (rename(&shell, "old.txt", "new.txt").check(), rename(&shell, "old.txt", "b.txt").check());

    // Assert
    assert_eq!((free, taken), (Ok(()), Err(FileRenameError::AlreadyExists { path: shell.path("b.txt") })));
}

/// Covers RENAME-037: the message names the file, as the box and the status bar show it.
#[test]
fn change_files_and_rename_when_the_name_is_taken_should_name_the_file() {
    // Arrange
    let shell = shell(false);
    fs::write(shell.path("new.txt"), "theirs").expect("the file can be written");

    // Act
    let outcome = change(&shell);

    // Assert
    assert_eq!(outcome.map_err(|error| error.to_string()), Err("'new.txt' already exists".to_owned()));
    let path = shell.path("new.txt");
    assert_eq!(FileRenameError::Missing { path: path.clone() }.path(), Some(path.as_path()));
    assert_eq!(FileRenameError::Name { name: "Con".to_owned(), error: NewItemNameError::Reserved }.path(), None);
}

/// Covers RENAME-037: what is itself a link keeps its name. A link to a folder stands for one to a file, which Windows makes with a special right only.
#[test]
fn change_files_and_rename_when_the_file_is_a_link_should_change_nothing() {
    // Arrange
    let shell = GlobalShell::new(&[("b.txt", BEFORE), ("real/any.txt", BEFORE)]).expect("the shell can be set up");
    link_folder(&shell.path("real"), &shell.path("link.txt")).expect("the folder can be linked");
    let files = vec![shell.edits_of("b.txt", ("old", "new"))];

    // Act
    let outcome = shell.change_files_and_rename(RENAME, files, rename(&shell, "link.txt", "new.txt"));

    // Assert
    assert_eq!(outcome, Err(FileChangesError::Rename(FileRenameError::Link { path: shell.path("link.txt") })));
    assert_eq!((names(&shell), shell.on_disk("b.txt")), (["b.txt", "link.txt", "real"].map(str::to_owned).to_vec(), BEFORE.to_owned()));
}

/// Covers RENAME-037 and RENAME-022: a link to a folder above the file changes nothing, for an open and for a closed file, and undo and redo go the same way.
#[test]
fn change_files_and_rename_when_a_folder_above_is_a_link_should_rename_the_file_there() {
    for is_open in [true, false] {
        // Arrange
        let shell = GlobalShell::new(&[("real/old.txt", BEFORE)]).expect("the shell can be set up");
        link_folder(&shell.path("real"), &shell.path("link")).expect("the folder can be linked");
        if is_open {
            shell.open("link/old.txt");
        }
        let files = vec![shell.edits_of("link/old.txt", ("old", "new"))];
        let there = |name: &str| (shell.path(&format!("real/{name}")).exists(), shell.entry(&format!("link/{name}")).is_some());

        // Act
        let outcome = shell.change_files_and_rename(RENAME, files, rename(&shell, "link/old.txt", "link/new.txt"));

        // Assert
        assert_eq!((outcome, shell.texts(["link/new.txt"])), (Ok(()), [AFTER.to_owned()]), "is open: {is_open}");
        assert_eq!((there("old.txt"), there("new.txt")), ((false, false), (true, is_open)), "is open: {is_open}");
        shell.run(UNDO_GLOBAL, &[]);
        assert_eq!((there("old.txt"), there("new.txt")), ((true, is_open), (false, false)), "is open: {is_open}: {}", shell.status());
        assert_eq!(shell.texts(["link/old.txt"]), [BEFORE], "is open: {is_open}");
        shell.run(REDO_GLOBAL, &[]);
        assert_eq!((there("old.txt"), there("new.txt")), ((false, false), (true, is_open)), "is open: {is_open}: {}", shell.status());
        assert_eq!(shell.texts(["link/new.txt"]), [AFTER], "is open: {is_open}");
    }
}

/// Covers RENAME-034 and RENAME-037: a link in an agent's folder that leads out of it does not let the agent rename there, and it hears nothing of the names.
#[test]
fn change_files_and_rename_when_a_link_leaves_the_folder_of_an_agent_should_refuse() {
    for new_name in ["new.txt", "taken.txt"] {
        // Arrange
        let shell = GlobalShell::new(&[("own/a.txt", BEFORE), ("other/old.txt", BEFORE), ("other/taken.txt", "theirs")]).expect("the shell can be set up");
        link_folder(&shell.path("other"), &shell.path("own").join("link")).expect("the folder can be linked");
        let origin = agent_in(&shell, "own", &[CHANGE_CLOSED_FILES.name, RENAME_AND_MOVE_FILES.name]);
        let files = vec![shell.edits_of("own/a.txt", ("old", "new"))];

        // Act
        let started = shell.start_renaming_for(origin, RENAME, files, rename(&shell, "own/link/old.txt", &format!("own/link/{new_name}")));
        shell.context.run_until_parked();

        // Assert
        assert_eq!(started.outcome(), Some(Err(FileChangesError::Refused { refusal: OUTSIDE_REFUSAL.to_owned() })), "{new_name}");
        assert_eq!([shell.on_disk("own/a.txt"), shell.on_disk("other/old.txt")], [BEFORE; 2], "{new_name}");
    }
}

/// Covers FILEOP-076: the letter case alone can change, for an open and for a closed file, and is taken back.
#[test]
fn change_files_and_rename_when_only_the_letter_case_changes_should_change_it() {
    for is_open in [true, false] {
        // Arrange
        let shell = shell(is_open);

        // Act
        let outcome = shell.change_files_and_rename(RENAME, edits(&shell), rename(&shell, "old.txt", "Old.txt"));

        // Assert
        assert_eq!((outcome, names(&shell)), (Ok(()), ["Old.txt", "b.txt"].map(str::to_owned).to_vec()), "is open: {is_open}");
        assert_eq!(shell.texts(["Old.txt", "b.txt"]), [AFTER; 2], "is open: {is_open}");
        assert_eq!(shell.open_names(), if is_open { vec!["Old.txt"] } else { Vec::new() }, "is open: {is_open}");
        shell.run(UNDO_GLOBAL, &[]);
        assert_eq!(names(&shell), ["b.txt", "old.txt"], "is open: {is_open}: {}", shell.status());
        assert_eq!(shell.texts(["old.txt", "b.txt"]), [BEFORE; 2], "is open: {is_open}");
    }
}

/// Covers RENAME-037: a file that another program makes under the new name at any moment is never replaced, and all is changed or nothing.
#[test]
fn change_files_and_rename_when_the_name_is_taken_meanwhile_should_never_replace_it() {
    let (mut changed_count, mut refused_count) = (0, 0);
    for step_count in 0..MOST_STEPS {
        // Arrange
        let shell = shell(true);
        let started = start(&shell, CommandOrigin::User);
        let has_more = (0..step_count).all(|_| shell.context.executor().tick());
        let was_made = fs::File::create_new(shell.path("new.txt")).is_ok();

        // Act
        shell.context.run_until_parked();

        // Assert
        let case = format!("after {step_count} steps");
        if was_made {
            refused_count += 1;
            let taken = FileRenameError::AlreadyExists { path: shell.path("new.txt") };
            assert_eq!(started.outcome(), Some(Err(FileChangesError::Rename(taken))), "{case}");
            assert_unchanged(&shell, true, &case);
            assert_eq!(fs::read_to_string(shell.path("new.txt")).ok().as_deref(), Some(""), "{case}");
        } else {
            changed_count += 1;
            assert_eq!(started.outcome(), Some(Ok(())), "{case}");
            assert_changed(&shell, true, &case);
        }
        if !has_more {
            break;
        }
    }
    assert!(changed_count > 0 && refused_count > 1, "{changed_count} went through and {refused_count} did not");
}

/// Covers RENAME-032 and RENAME-037: when a program holds the file so that it cannot be renamed, what was written is put back.
#[cfg(windows)]
#[test]
fn change_files_and_rename_when_a_program_holds_the_file_should_put_the_others_back() {
    use std::os::windows::fs::OpenOptionsExt as _;

    // Arrange
    let shell = shell(true);
    let held = fs::File::options().read(true).share_mode(3).open(shell.path("old.txt")).expect("the file can be opened");

    // Act
    let outcome = change(&shell);
    drop(held);

    // Assert
    let error = outcome.expect_err("a file that is held cannot be renamed");
    let is_told = matches!(&error, FileChangesError::Rename(FileRenameError::Failed { path, .. }) if path.ends_with("old.txt"));
    assert!(is_told, "unexpected error: {error:?}");
    assert_unchanged(&shell, true, "held");
    assert_eq!(names(&shell), ["b.txt", "old.txt"]);
    assert_eq!(change(&shell), Ok(()));
}

/// Covers RENAME-032 and RENAME-037: whenever the document is edited or closed meanwhile, all is changed or nothing, the name on the disk too.
#[test]
fn change_files_and_rename_when_the_document_changes_meanwhile_should_change_all_or_none() {
    for is_closed in [false, true] {
        let (mut changed_count, mut refused_count) = (0, 0);
        for step_count in 0..MOST_STEPS {
            // Arrange
            let shell = shell(true);
            let started = start(&shell, CommandOrigin::User);
            let has_more = (0..step_count).all(|_| shell.context.executor().tick());
            let name = shell.open_names().remove(0);

            // Act
            if is_closed && name == "old.txt" {
                shell.close(&name, "dont-save");
            } else if !is_closed {
                shell.type_at_start(&name, "typed ");
            }
            shell.context.run_until_parked();

            // Assert
            let case = format!("closed: {is_closed}, after {step_count} steps");
            if started.outcome() == Some(Ok(())) {
                changed_count += 1;
                assert_eq!((names(&shell), shell.on_disk("b.txt")), (["b.txt", "new.txt"].map(str::to_owned).to_vec(), AFTER.to_owned()), "{case}");
                assert!(shell.entry("new.txt").is_some(), "{case}");
            } else {
                refused_count += 1;
                assert_eq!((names(&shell), shell.on_disk("b.txt")), (["b.txt", "old.txt"].map(str::to_owned).to_vec(), BEFORE.to_owned()), "{case}");
                assert_eq!(shell.entry("old.txt").is_some(), !is_closed, "{case}");
            }
            if !has_more {
                break;
            }
        }
        assert!(changed_count > 0 && refused_count > 1, "closed: {is_closed}: {changed_count} went through and {refused_count} did not");
    }
}

/// Covers RENAME-037 and FILECMD-037: whenever the document is saved meanwhile, its text reaches the file under the name that it has in the end, and the other
/// name does not come back.
#[test]
fn change_files_and_rename_when_the_document_is_saved_meanwhile_should_not_make_the_old_file_again() {
    for step_count in 0..MOST_STEPS {
        // Arrange
        let shell = shell(true);
        shell.type_at_start("old.txt", "typed ");
        let started = start(&shell, CommandOrigin::User);
        let has_more = (0..step_count).all(|_| shell.context.executor().tick());

        // Act
        shell.start_for(CommandOrigin::User, "file.save", &[]);
        shell.context.run_until_parked();

        // Assert
        let case = format!("after {step_count} steps: {:?}", started.outcome());
        assert_eq!((started.outcome(), names(&shell)), (Some(Ok(())), ["b.txt", "new.txt"].map(str::to_owned).to_vec()), "{case}");
        assert!(["typed old text", "typed new text"].contains(&shell.on_disk("new.txt").as_str()), "{case}: {}", shell.on_disk("new.txt"));
        if !has_more {
            break;
        }
    }
}

/// Covers RENAME-032: whoever drops the task gives the change up, and the name is put back with the texts.
#[test]
fn change_files_and_rename_when_the_task_is_dropped_should_change_all_or_none() {
    let mut put_back_count = 0;
    for step_count in 0..MOST_STEPS {
        // Arrange
        let shell = shell(true);
        let started = start(&shell, CommandOrigin::User);
        let has_more = (0..step_count).all(|_| shell.context.executor().tick());
        let was_written = shell.on_disk("b.txt") == AFTER;

        // Act
        drop::<StartedChange>(started);
        shell.context.run_until_parked();

        // Assert
        let case = format!("after {step_count} steps");
        if shell.entry("new.txt").is_some() {
            assert_changed(&shell, true, &case);
        } else {
            assert_unchanged(&shell, true, &case);
            assert_eq!(names(&shell), ["b.txt", "old.txt"], "{case}");
            put_back_count += usize::from(was_written);
        }
        if !has_more {
            break;
        }
    }
    assert!(put_back_count > 0, "nothing was ever put back");
}

/// Covers RENAME-032 and UNDOREDO-052: when a document refuses its part after the file was renamed, everything is put back.
#[test]
fn change_files_and_rename_when_a_document_refuses_should_put_the_name_back() {
    // Arrange
    let shell = GlobalShell::new(&[("old.txt", BEFORE), ("b.txt", BEFORE), ("refusing.txt", BEFORE)]).expect("the shell can be set up");
    shell.open("old.txt");
    shell.open("refusing.txt");
    let files = ["old.txt", "b.txt", "refusing.txt"].map(|name| shell.edits_of(name, ("old", "new"))).into();

    // Act
    let outcome = shell.change_files_and_rename(RENAME, files, rename(&shell, "old.txt", "new.txt"));

    // Assert
    assert!(matches!(&outcome, Err(FileChangesError::File { path, .. }) if path.ends_with("refusing.txt")), "unexpected outcome: {outcome:?}");
    assert_unchanged(&shell, true, "refused");
    assert_eq!(names(&shell), ["b.txt", "old.txt", "refusing.txt"]);
}

/// Covers RENAME-034, FILEOP-211 and FILEOP-212: an agent needs Rename and Move Files for the name, also of an open file, and Change Closed Files besides for a
/// closed one. In a folder that it may not use it is refused before it hears anything of the new name.
#[test]
fn change_files_and_rename_when_an_agent_wants_it_should_need_the_permissions_and_folders() {
    let both = [CHANGE_CLOSED_FILES.name, RENAME_AND_MOVE_FILES.name];
    let cases = [
        ("neither", &[][..], Some(permission_refusal(&CHANGE_CLOSED_FILES))),
        ("no renaming", &both[..1], Some(permission_refusal(&RENAME_AND_MOVE_FILES))),
        ("both", &both[..], None),
    ];
    for (case, permitted, refusal) in cases {
        // Arrange
        let shell = shell(true);
        let origin = agent(&shell, permitted);

        // Act
        let started = start(&shell, origin);
        shell.context.run_until_parked();

        // Assert
        if let Some(refusal) = refusal {
            let Some(Err(FileChangesError::Refused { refusal: told })) = started.outcome() else { panic!("{case}: {:?}", started.outcome()) };
            assert!(told == refusal || case == "neither", "{case}: {told}");
            assert_unchanged(&shell, true, case);
        } else {
            assert_eq!(started.outcome(), Some(Ok(())), "{case}");
            assert_changed(&shell, true, case);
        }
    }

    // Arrange
    let shell = GlobalShell::new(&[("own/a.txt", BEFORE), ("other/old.txt", BEFORE), ("other/new.txt", "theirs")]).expect("the shell can be set up");
    let origin = agent_in(&shell, "own", &both);

    // Act
    let files = vec![shell.edits_of("own/a.txt", ("old", "new"))];
    let started = shell.start_renaming_for(origin, RENAME, files, rename(&shell, "other/old.txt", "other/new.txt"));
    shell.context.run_until_parked();

    // Assert
    assert_eq!(started.outcome(), Some(Err(FileChangesError::Refused { refusal: OUTSIDE_REFUSAL.to_owned() })));
    assert_eq!(shell.on_disk("own/a.txt"), BEFORE);
}

/// Covers RENAME-034 and RENAME-037: whenever the user takes the permission away, all is changed or nothing, and it is asked again right before the disk is
/// touched: that the writing has begun shows one step later at the most.
#[test]
fn change_files_and_rename_when_the_permission_goes_meanwhile_should_change_all_or_none() {
    let (mut refused_count, mut late_steps) = (0, Vec::new());
    for step_count in 0..MOST_STEPS {
        // Arrange
        let shell = shell(true);
        let origin = agent(&shell, &[CHANGE_CLOSED_FILES.name, RENAME_AND_MOVE_FILES.name]);
        let started = start(&shell, origin);
        let has_more = (0..step_count).all(|_| shell.context.executor().tick());

        let was_begun = shell.on_disk("b.txt") == AFTER;

        // Act
        shell.context.update(|app| switch_agent_permissions_off(app, &[RENAME_AND_MOVE_FILES.name]));
        shell.context.run_until_parked();

        // Assert
        let case = format!("after {step_count} steps");
        if started.outcome() == Some(Ok(())) {
            assert_changed(&shell, true, &case);
            if !was_begun {
                late_steps.push(step_count);
            }
        } else {
            refused_count += 1;
            let refusal = permission_refusal(&RENAME_AND_MOVE_FILES);
            assert_eq!(started.outcome(), Some(Err(FileChangesError::Refused { refusal })), "{case}");
            assert_unchanged(&shell, true, &case);
        }
        if !has_more {
            break;
        }
    }
    assert!(refused_count > 1, "it was never refused after the work had begun");
    assert!(late_steps.len() <= 1, "the writing began after the loss: {late_steps:?}");
}

/// Covers RENAME-034 and RENAME-037: when only a name changes, and the permission goes before the file has the new one, the file keeps its name.
#[test]
fn change_files_and_rename_when_the_permission_goes_before_the_name_should_keep_it() {
    for step_count in 0..MOST_STEPS {
        // Arrange
        let shell = shell(true);
        let origin = agent(&shell, &[RENAME_AND_MOVE_FILES.name]);
        let started = shell.start_renaming_for(origin, RENAME, Vec::new(), rename(&shell, "old.txt", "new.txt"));
        (0..step_count).all(|_| shell.context.executor().tick());
        if names(&shell) != ["b.txt", "old.txt"] {
            break;
        }

        // Act
        shell.context.update(|app| switch_agent_permissions_off(app, &[RENAME_AND_MOVE_FILES.name]));
        shell.context.run_until_parked();

        // Assert
        let case = format!("after {step_count} steps");
        let refusal = permission_refusal(&RENAME_AND_MOVE_FILES);
        assert_eq!(started.outcome(), Some(Err(FileChangesError::Refused { refusal })), "{case}");
        assert_unchanged(&shell, true, &case);
    }
}

/// Covers RENAME-034: an agent needs the permission to take the name back too, also when no closed file is written.
#[test]
fn undo_when_an_agent_takes_a_rename_back_should_need_the_permission() {
    // Arrange
    let shell = shell(true);
    let files = vec![shell.edits_of("old.txt", ("old", "new"))];
    assert_eq!(shell.change_files_and_rename(RENAME, files, rename(&shell, "old.txt", "new.txt")), Ok(()));
    let origin = agent(&shell, &[]);

    // Act
    let refused = shell.run_for(origin, UNDO_GLOBAL, &[]);
    let names_after_refusal = names(&shell);
    shell.context.update(|app| switch_agent_permissions_on(app, &[RENAME_AND_MOVE_FILES.name]));
    shell.run_for(origin, UNDO_GLOBAL, &[]);

    // Assert
    assert!(!matches!(refused, CommandOutcome::Completed | CommandOutcome::Started { .. }), "unexpected outcome: {refused:?}");
    assert_eq!(names_after_refusal, ["b.txt", "new.txt"]);
    assert_unchanged(&shell, true, "with the permission");
}

/// Covers RENAME-037 and UNDOREDO-052: a file that is in the way of the old name, or a file that is gone, stops undo, and the status bar names it.
#[test]
fn undo_when_the_name_cannot_be_put_back_should_change_nothing_and_say_why() {
    for is_gone in [false, true] {
        // Arrange
        let shell = shell(true);
        assert_eq!(change(&shell), Ok(()));
        let in_the_way = if is_gone { "new.txt" } else { "old.txt" };
        if is_gone { fs::remove_file(shell.path("new.txt")) } else { fs::write(shell.path("old.txt"), "theirs") }.expect("the disk can be changed");

        // Act
        shell.run(UNDO_GLOBAL, &[]);

        // Assert
        assert!(shell.status().contains(in_the_way), "is gone: {is_gone}: {}", shell.status());
        assert_eq!((shell.texts(["new.txt", "b.txt"]), shell.on_disk("b.txt")), ([AFTER; 2].map(str::to_owned), AFTER.to_owned()), "is gone: {is_gone}");
        assert!(is_gone || shell.on_disk("old.txt") == "theirs");
        assert_eq!(shell.global_enabled(), (true, false), "is gone: {is_gone}");
    }
}

/// Covers UNDOREDO-057: whenever the document is edited while undo is under way, all is taken back or nothing, the name on the disk too.
#[test]
fn undo_when_the_document_is_edited_meanwhile_should_take_back_all_or_nothing() {
    let (mut taken_count, mut refused_count) = (0, 0);
    for step_count in 0..MOST_STEPS {
        // Arrange
        let shell = shell(true);
        assert_eq!(change(&shell), Ok(()));
        shell.start_for(CommandOrigin::User, UNDO_GLOBAL, &[]);
        let has_more = (0..step_count).all(|_| shell.context.executor().tick());
        let name = shell.open_names().remove(0);

        // Act
        shell.type_at_start(&name, "typed ");
        shell.context.run_until_parked();

        // Assert
        let case = format!("after {step_count} steps: {}", shell.status());
        let is_taken = shell.entry("old.txt").is_some();
        let (expected, text) = if is_taken { ("old.txt", BEFORE) } else { ("new.txt", AFTER) };
        *if is_taken { &mut taken_count } else { &mut refused_count } += 1;
        assert_eq!((names(&shell), shell.on_disk("b.txt")), (["b.txt", expected].map(str::to_owned).to_vec(), text.to_owned()), "{case}");
        assert_eq!(shell.texts([expected]), [format!("typed {text}")], "{case}");
        if !has_more {
            break;
        }
    }
    assert!(taken_count > 0 && refused_count > 1, "{taken_count} were taken back and {refused_count} were not");
}

/// Covers RENAME-037 and UNDOREDO-051: a document that was closed since, saved or not, is no obstacle: the name is taken back on the disk.
#[test]
fn undo_when_the_document_was_closed_since_should_take_the_name_back_on_disk() {
    for answer in ["dont-save", "save"] {
        // Arrange
        let shell = shell(true);
        assert_eq!(change(&shell), Ok(()));
        shell.close("new.txt", answer);

        // Act
        shell.run(UNDO_GLOBAL, &[]);

        // Assert
        assert_unchanged(&shell, false, &format!("{answer}: {}", shell.status()));
        assert_eq!(names(&shell), ["b.txt", "old.txt"], "{answer}");
    }
}

/// Covers RENAME-037: a document that was saved under another name since is not touched, and undo stops with the reason.
#[test]
fn undo_when_the_document_was_saved_under_another_name_should_stop() {
    // Arrange
    let shell = shell(true);
    assert_eq!(change(&shell), Ok(()));
    shell.run("file.save-as", &[("path", &shell.path("other.txt").to_string_lossy())]);
    assert!(shell.entry("other.txt").is_some(), "it was not saved: {}", shell.status());

    // Act
    shell.run(UNDO_GLOBAL, &[]);

    // Assert
    assert_eq!(
        (shell.texts(["other.txt", "b.txt"]), names(&shell)),
        ([AFTER; 2].map(str::to_owned), ["b.txt", "new.txt", "other.txt"].map(str::to_owned).to_vec())
    );
    assert!(shell.status().contains("new.txt") || shell.status().contains("another name"), "{}", shell.status());
}

/// Covers UNDOREDO-048: an action from before the rename finds the file under its new name, and under the old one once that is back.
#[test]
fn undo_when_an_earlier_action_changed_the_file_should_find_it_under_its_name() {
    // Arrange
    let shell = GlobalShell::new(&[("old.txt", "first old"), ("b.txt", "first old")]).expect("the shell can be set up");
    shell.replace(&["old.txt", "b.txt"], ("first", "second"), "Replace").expect("the files can be changed");
    assert_eq!(change(&shell), Ok(()));

    // Act
    shell.run(UNDO_GLOBAL, &[]);
    let after_first = (names(&shell), shell.on_disk("old.txt"));
    shell.run(UNDO_GLOBAL, &[]);

    // Assert
    assert_eq!(after_first, (["b.txt", "old.txt"].map(str::to_owned).to_vec(), "second old".to_owned()));
    assert_eq!(shell.texts(["old.txt", "b.txt"]), ["first old"; 2], "{}", shell.status());
}

/// Covers RENAME-037 and FILEOP-191 to FILEOP-193: those who follow renames hear both names once for each direction, and the language host hears of both paths.
#[test]
fn change_files_and_rename_when_done_should_tell_everybody() {
    // Arrange
    let shell = shell(true);
    let told: Rc<RefCell<Vec<(PathBuf, PathBuf)>>> = Rc::default();
    let heard = Rc::clone(&told);
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    expect_other_threads(&shell.context);
    let mut host = fake_host.start_with_workspace(&client).expect("the host starts");
    shell.context.update(|app| {
        LanguageHost::set(app, client.clone());
        RenamedFiles::follow(app, move |old, new, _| heard.borrow_mut().push((old.to_path_buf(), new.to_path_buf())));
    });

    // Act
    let outcome = change(&shell);

    // Assert
    assert_eq!(outcome, Ok(()));
    let mut changes: Vec<String> = host.told_changes(&client).expect("the messages arrive").concat();
    changes.sort();
    assert_eq!(changes, ["b.txt", "new.txt", "old.txt"].map(|name| shell.path(name).to_string_lossy().into_owned()));
    shell.run(UNDO_GLOBAL, &[]);
    let (old, new) = (shell.path("old.txt"), shell.path("new.txt"));
    assert_eq!(*told.borrow(), [(old.clone(), new.clone()), (new, old)]);
}

/// Covers RENAME-022, DIAG-016 and FILEOP-192: after each direction the language host hears of the name that is gone once no document has it any more, also in
/// an undo and a redo, so that nothing is declared twice.
#[test]
fn change_files_and_rename_when_undone_and_redone_should_tell_the_language_host_that_the_other_name_is_gone() {
    // Arrange
    let shell = shell(true);
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    expect_other_threads(&shell.context);
    let mut host = fake_host.start_with_workspace(&client).expect("the host starts");
    let (mirrored, dispatcher) = (client.clone(), shell.context.dispatcher.clone());
    let text = TextSnapshot::new(BEFORE, TextVersion::default());
    client.open_document(&shell.path("old.txt"), &text);
    shell.context.update(|app| {
        LanguageHost::set(app, client.clone());
        RenamedFiles::follow(app, move |old, new, _| {
            // What was begun in the background before is done before the document follows, as it nearly always is with several threads.
            while dispatcher.tick(true) {}
            // The editor of a language does this with its document.
            mirrored.close_document(old);
            mirrored.open_document(new, &text);
        });
    });
    assert_eq!(change(&shell), Ok(()));
    host.told_changes(&client).expect("the messages arrive");

    for (command, gone) in [(UNDO_GLOBAL, "new.txt"), (REDO_GLOBAL, "old.txt")] {
        // Act
        shell.run(command, &[]);

        // Assert
        let told = host.told_changes(&client).expect("the messages arrive").concat();
        assert!(told.contains(&shell.path(gone).to_string_lossy().into_owned()), "{command}: {told:?}");
    }
}

/// Covers FILEOP-075 and RENAME-037: whether any file may have a name is told by the name alone, for a folder that is not there too.
#[test]
fn check_name_when_no_file_may_have_the_name_should_say_so_without_the_disk() {
    let folder = Path::new("a folder that is not there");
    for (name, is_possible) in [("Hamper.cs", true), ("Con.cs", false), ("a?b.cs", false), (&format!("{}.cs", "a".repeat(253)), false)] {
        // Act
        let checked = FileRename::new(folder.join("Basket.cs"), folder.join(name)).check_name();

        // Assert
        assert_eq!(checked.is_ok(), is_possible, "{name}: {checked:?}");
    }
}

/// Covers RENAME-032 and RENAME-037: nobody else in Rustide has either name while the change runs, and everybody can have both afterwards.
#[test]
fn change_files_and_rename_when_running_should_hold_both_names() {
    // Arrange
    let shell = shell(true);
    let files_in_change = shell.context.update(FilesInChange::of);
    let folder = shell.path("").canonicalize().expect("the folder is there");
    let paths = ["old.txt", "new.txt"].map(|name| folder.join(name));
    let started = start(&shell, CommandOrigin::User);
    while !shell.path("new.txt").exists() {
        assert!(shell.context.executor().tick(), "the file was never renamed");
    }

    // Act
    let are_held = paths.each_ref().map(|path| files_in_change.try_hold([path.as_path()]).is_err());
    shell.context.run_until_parked();

    // Assert
    assert_eq!((are_held, started.outcome()), ([true; 2], Some(Ok(()))));
    assert!(files_in_change.try_hold(paths.iter().map(PathBuf::as_path)).is_ok(), "a name is still held");
}
