//! Integration tests for [`GlobalActions::change_files`](rustide_user_interface::GlobalActions::change_files): a change of several files that is made in all of
//! them or in none (specs/editor/rename.md, RENAME-030 to RENAME-033; specs/editor/quick-actions.md, QUICKACT-012 and QUICKACT-028).

use std::{fs, path::Path};

use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_host_protocol::{DocumentChange, FileEdits, Utf16Offset};
use rustide_testkit::link_folder;
use rustide_user_interface::{AgentConnections, AgentFolders, FileChangesError, FilesInChange, FolderPlace, OUTSIDE_REFUSAL, UndoDirection};

use crate::global_shell::{GlobalShell, StartedChange, file_edits};

/// The files of most tests.
const NAMES: [&str; 3] = ["a.txt", "b.txt", "c.txt"];

/// The text of each file at first.
const BEFORE: &str = "old text";

/// The text of each file after the change.
const AFTER: &str = "new text";

/// The texts of [`NAMES`] at first.
const ALL_BEFORE: [&str; 3] = [BEFORE; 3];

/// The texts of [`NAMES`] after the change.
const ALL_AFTER: [&str; 3] = [AFTER; 3];

/// What the change is called.
const TITLE: &str = "Remove unnecessary usings";

/// Takes the last global action back.
const UNDO_GLOBAL: &str = "edit.undo-last-global-action";

/// Makes the global action again that was taken back last.
const REDO_GLOBAL: &str = "edit.redo-last-global-action";

/// Returns the shell with the files [`NAMES`] and one that no editor opens. The first file is open.
///
/// # Panics
///
/// Panics when it cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test")]
fn shell() -> GlobalShell {
    let shell = GlobalShell::new(&[("a.txt", BEFORE), ("b.txt", BEFORE), ("c.txt", BEFORE), ("d.bin", BEFORE)]).expect("the shell can be set up");
    shell.open("a.txt");
    shell
}

/// Returns what changes the files `names` of `shell`, each in the text that it has now.
fn edits(shell: &GlobalShell, names: &[&str]) -> Vec<FileEdits> {
    names.iter().map(|name| shell.edits_of(name, ("old", "new"))).collect()
}

/// Returns why the file stands in the way that `outcome` names, which has to be `name`.
///
/// # Panics
///
/// Panics when it names another file or none, which makes the test fail.
#[expect(clippy::panic, reason = "an outcome that does not name the file must fail the test")]
#[track_caller]
fn reason_about(name: &str, outcome: Result<(), FileChangesError>) -> String {
    match outcome {
        Err(FileChangesError::File { path, reason }) if path.ends_with(name) => reason,
        other => panic!("{name} was not named: {other:?}"),
    }
}

/// Covers QUICKACT-012 and QUICKACT-028: files that are not open are opened behind the active document and changed, and nothing is written.
#[test]
fn change_files_when_some_are_closed_should_open_them_and_leave_them_unsaved() {
    // Arrange
    let shell = shell();

    // Act
    let outcome = shell.change_files(TITLE, edits(&shell, &NAMES));

    // Assert
    assert_eq!(outcome, Ok(()));
    assert_eq!(shell.texts(NAMES), ALL_AFTER);
    assert!(NAMES.iter().all(|name| shell.on_disk(name) == BEFORE), "a file was written");
    let is_dirty = |name| shell.entry(name).is_some_and(|entry| shell.context.read(|app| entry.is_dirty(app)));
    assert_eq!(NAMES.map(is_dirty), [true; 3]);
    assert_eq!(shell.active_name().as_deref(), Some("a.txt"), "another document came to the front");
}

/// Covers UNDOREDO-052 and QUICKACT-028: the change is one step with its title over all files, and one undo in any of them takes all of it back.
#[test]
fn change_files_when_undone_and_redone_should_go_through_all_files_at_once() {
    // Arrange
    let shell = shell();

    // Act
    let outcome = shell.change_files(TITLE, edits(&shell, &NAMES));

    // Assert
    assert_eq!(outcome, Ok(()));
    let entry = shell.entry("b.txt").expect("the file was opened");
    assert_eq!(shell.context.read(|app| entry.step_count(UndoDirection::Undo, app)), 1);
    assert_eq!(shell.state_at("shell.undo-steps", "/globalAction"), TITLE);
    shell.run("edit.undo", &[]);
    assert_eq!((shell.texts(NAMES), shell.global_enabled()), (ALL_BEFORE.map(str::to_owned), (false, true)));
    shell.run(REDO_GLOBAL, &[]);
    assert_eq!(shell.texts(NAMES), ALL_AFTER);
    shell.run(UNDO_GLOBAL, &[]);
    assert_eq!(shell.texts(NAMES), ALL_BEFORE);
}

/// Covers QUICKACT-012 and UNDOREDO-045: a change of one file only is an ordinary step of it, also when it was not open.
#[test]
fn change_files_when_there_is_one_file_should_make_an_ordinary_step() {
    for name in ["a.txt", "b.txt"] {
        // Arrange
        let shell = shell();

        // Act
        let outcome = shell.change_files(TITLE, edits(&shell, &[name]));

        // Assert
        assert_eq!((outcome, shell.texts([name])), (Ok(()), [AFTER.to_owned()]), "{name}");
        assert_eq!(shell.global_enabled(), (false, false), "{name}");
    }
}

/// Covers QUICKACT-028: a document that is still read when it is needed is waited for, whether it was open or not.
#[test]
fn change_files_when_documents_load_slowly_should_wait_for_them() {
    // Arrange
    let shell = GlobalShell::new(&[("a.txt", BEFORE), ("late-b.txt", BEFORE), ("late-c.txt", BEFORE)]).expect("the shell can be set up");
    let names = ["a.txt", "late-b.txt", "late-c.txt"];
    let files = edits(&shell, &names);
    let path = shell.path("late-b.txt");
    shell.start_for(CommandOrigin::User, "file.open-file", &[("path", &path.to_string_lossy())]);

    // Act
    let outcome = shell.change_files(TITLE, files);

    // Assert
    assert_eq!((outcome, shell.texts(names)), (Ok(()), ALL_AFTER.map(str::to_owned)));
}

/// Covers RENAME-032 and QUICKACT-028: when one file is not as the answer says, nothing is changed anywhere, nothing stays open, and the file is named.
#[test]
fn change_files_when_one_file_does_not_fit_should_change_none() {
    // Arrange
    let shell = shell();
    let good = |name: &str| shell.edits_of(name, ("old", "new"));
    let mut protected_by_size = good("c.txt");
    protected_by_size.path = shell.path("large.txt").to_string_lossy().into_owned();
    fs::File::create(shell.path("large.txt")).and_then(|file| file.set_len(64 * 1024 * 1024 + 1)).expect("the file can be made");
    let hash_of_other_text = file_edits(&shell.path("c.txt"), None, "other text", ("other", "new"));
    let missing = file_edits(&shell.path("gone.txt"), None, BEFORE, ("old", "new"));
    let cases = [
        ("another text on disk", "c.txt", hash_of_other_text.clone(), "changed"),
        ("an earlier version", "a.txt", FileEdits { version: good("a.txt").version.map(|version| version + 1), ..good("a.txt") }, "changed"),
        ("another text in the editor", "a.txt", FileEdits { path: good("a.txt").path, ..hash_of_other_text }, "changed"),
        ("a document that is closed", "c.txt", FileEdits { version: Some(0), text_hash: None, ..good("c.txt") }, "closed"),
        ("a file that is gone", "gone.txt", missing, "read"),
        ("a file without an editor", "d.bin", good("d.bin"), "editor"),
        ("a file that is too large", "large.txt", protected_by_size, "64 MB"),
    ];

    for (case, name, edits_of_it, expected) in cases {
        // Act
        let outcome = shell.change_files(TITLE, vec![good("b.txt"), edits_of_it]);

        // Assert
        let reason = reason_about(name, outcome);
        assert!(reason.contains(expected), "case: {case}: {reason}");
        assert_eq!((shell.texts(NAMES), shell.open_names()), (ALL_BEFORE.map(str::to_owned), vec!["a.txt".to_owned()]), "case: {case}");
    }
}

/// Covers QUICKACT-028: when no document was open, the first one that is opened becomes the active one, and none stays when the change fails.
#[test]
fn change_files_when_no_document_is_open_should_open_the_first_in_front_or_none() {
    // Arrange
    let shell = GlobalShell::new(&[("a.txt", BEFORE), ("b.txt", BEFORE), ("refusing.txt", BEFORE)]).expect("the shell can be set up");

    // Act
    let refused = shell.change_files(TITLE, edits(&shell, &["a.txt", "refusing.txt"]));
    let open_after_that = shell.open_names();
    let made = shell.change_files(TITLE, edits(&shell, &["a.txt", "b.txt"]));

    // Assert
    reason_about("refusing.txt", refused);
    assert_eq!((open_after_that, made), (Vec::new(), Ok(())));
    assert_eq!((shell.active_name().as_deref(), shell.open_names().len()), (Some("a.txt"), 2));
}

/// Covers RENAME-032: a file that another change of several files has in hand stops this one, which can be tried again afterwards.
#[test]
fn change_files_when_another_change_has_a_file_should_change_none() {
    // Arrange
    let shell = shell();
    let files = shell.context.update(FilesInChange::of);
    let hold = files.try_hold([shell.path("c.txt").canonicalize().expect("the file is there").as_path()]).expect("nobody has the file");

    // Act
    let outcome = shell.change_files(TITLE, edits(&shell, &NAMES));

    // Assert
    assert!(reason_about("c.txt", outcome).contains("being changed"));
    assert_eq!((shell.texts(NAMES), shell.open_names()), (ALL_BEFORE.map(str::to_owned), vec!["a.txt".to_owned()]));
    drop(hold);
    assert_eq!(shell.change_files(TITLE, edits(&shell, &NAMES)), Ok(()));
}

/// Covers RENAME-032: whenever a document is edited while the change is prepared, either all files have it or none has, and nothing that was typed is lost.
#[test]
fn change_files_when_a_document_is_edited_meanwhile_should_change_all_or_none() {
    let (mut changed_count, mut refused_count) = (0, 0);
    for step_count in 0..200 {
        // Arrange
        let shell = shell();
        let started = shell.start_change(TITLE, edits(&shell, &NAMES));
        let has_more = (0..step_count).all(|_| shell.context.executor().tick());
        shell.type_at_start("a.txt", "typed ");

        // Act
        shell.context.run_until_parked();

        // Assert
        if started.outcome() == Some(Ok(())) {
            changed_count += 1;
            assert_eq!(shell.texts(NAMES), ["typed new text", AFTER, AFTER], "after {step_count} steps");
        } else {
            refused_count += 1;
            reason_about("a.txt", started.outcome().expect("the change has ended"));
            assert_eq!(shell.texts(NAMES), ["typed old text", BEFORE, BEFORE], "after {step_count} steps");
            assert_eq!(shell.open_names(), ["a.txt"], "after {step_count} steps");
        }
        if !has_more {
            break;
        }
    }
    assert!(changed_count > 0 && refused_count > 1, "{changed_count} went through and {refused_count} did not");
}

/// Covers RENAME-032: when a document refuses its part, those before it are put back.
#[test]
fn change_files_when_a_document_refuses_should_put_the_others_back() {
    // Arrange
    let shell = GlobalShell::new(&[("a.txt", BEFORE), ("b.txt", BEFORE), ("refusing.txt", BEFORE)]).expect("the shell can be set up");
    shell.open("a.txt");
    let names = ["a.txt", "b.txt", "refusing.txt"];

    // Act
    let outcome = shell.change_files(TITLE, edits(&shell, &names));

    // Assert
    reason_about("refusing.txt", outcome);
    assert_eq!((shell.texts(names), shell.open_names()), (ALL_BEFORE.map(str::to_owned), vec!["a.txt".to_owned()]));
    assert_eq!(shell.global_enabled(), (false, false));
}

/// Covers QUICKACT-028: a document that was opened for the change stays when the user has gone to it meanwhile.
#[test]
fn change_files_when_the_user_goes_to_an_opened_document_should_leave_it_open() {
    // Arrange
    let shell = shell();
    let started = shell.start_change(TITLE, edits(&shell, &NAMES));
    while shell.entry("b.txt").is_none() {
        assert!(shell.context.executor().tick(), "the file was never opened");
    }
    shell.start_for(CommandOrigin::User, "file.open-file", &[("path", &shell.path("b.txt").to_string_lossy())]);
    shell.type_at_start("a.txt", "typed ");

    // Act
    shell.context.run_until_parked();

    // Assert
    assert!(started.outcome().is_some_and(|outcome| outcome.is_err()), "the edit did not stop the change");
    assert_eq!(shell.open_names(), ["b.txt", "a.txt"]);
}

/// Covers QUICKACT-028: 100 files are opened at most.
#[test]
fn change_files_when_too_many_would_be_opened_should_open_none() {
    // Arrange
    let names: Vec<String> = (0..102).map(|number| format!("{number}.txt")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), BEFORE)).collect();
    let shell = GlobalShell::new(&files).expect("the shell can be set up");
    shell.open("0.txt");
    let edits_of = |count: usize| names.iter().take(count).map(|name| shell.edits_of(name, ("old", "new"))).collect::<Vec<_>>();

    // Act
    let refused = shell.change_files(TITLE, edits_of(102));
    let open_after_that = shell.open_names().len();
    let made = shell.change_files(TITLE, edits_of(101));

    // Assert
    assert_eq!((refused, open_after_that), (Err(FileChangesError::TooManyToOpen { count: 101 }), 1));
    assert_eq!((made, shell.open_names().len()), (Ok(()), 101));
}

/// Covers RENAME-033: an answer that cannot be used is refused as a whole, before anything is opened or after the texts were read.
#[test]
fn change_files_when_the_answer_cannot_be_used_should_refuse_it() {
    // Arrange
    let shell = shell();
    let good = |name: &str| shell.edits_of(name, ("old", "new"));
    let outside = DocumentChange { start: Utf16Offset::new(8), end: Utf16Offset::new(9), text: String::new() };
    let cases = [
        ("a relative path", FileEdits { path: "c.txt".to_owned(), ..good("c.txt") }),
        ("a file twice", good("b.txt")),
        ("version and hash", FileEdits { version: Some(0), ..good("c.txt") }),
        ("a place outside a closed file", FileEdits { edits: vec![outside.clone()], ..good("c.txt") }),
        ("a place outside a document", FileEdits { edits: vec![outside], ..good("a.txt") }),
    ];

    for (case, second) in cases {
        // Act
        let outcome = shell.change_files(TITLE, vec![good("b.txt"), second]);

        // Assert
        assert!(matches!(outcome, Err(FileChangesError::Unusable(_))), "case: {case}: {outcome:?}");
        assert_eq!((shell.texts(NAMES), shell.open_names()), (ALL_BEFORE.map(str::to_owned), vec!["a.txt".to_owned()]), "case: {case}");
    }
}

/// Nothing to change is no error and leaves no step.
#[test]
fn change_files_when_nothing_changes_should_open_nothing() {
    // Arrange
    let shell = shell();
    let same = shell.edits_of("b.txt", ("old", "old"));
    let cases = [("no file", Vec::new()), ("no edit", vec![FileEdits { edits: Vec::new(), ..same.clone() }]), ("the same text", vec![same])];

    for (case, files) in cases {
        // Act
        let outcome = shell.change_files(TITLE, files);

        // Assert
        assert_eq!((outcome, shell.open_names(), shell.global_enabled()), (Ok(()), vec!["a.txt".to_owned()], (false, false)), "case: {case}");
    }
}

/// Covers RENAME-032: a file that two paths lead to is changed once when both have the same edits, and otherwise stops the change. So it is found when it is
/// open by the other path.
#[test]
fn change_files_when_two_paths_lead_to_a_file_should_change_it_once() {
    // Arrange
    let set_up = || {
        let shell = GlobalShell::new(&[("a.txt", BEFORE), ("real/b.txt", BEFORE)]).expect("the shell can be set up");
        link_folder(&shell.path("real"), &shell.path("link")).expect("the folder can be linked");
        shell.open("a.txt");
        shell
    };
    let paths = |shell: &GlobalShell, new: &str| vec![shell.edits_of("real/b.txt", ("old", "new")), shell.edits_of("link/b.txt", ("old", new))];
    let (same, different, open) = (set_up(), set_up(), set_up());
    let hash_only = open.edits_of("link/b.txt", ("old", "new"));
    open.open("real/b.txt");

    // Act
    let outcome = same.change_files(TITLE, paths(&same, "new"));
    let refused = different.change_files(TITLE, paths(&different, "newer"));
    let in_document = open.change_files(TITLE, vec![hash_only]);

    // Assert
    assert_eq!((outcome, same.texts(["real/b.txt"]), same.open_names().len()), (Ok(()), [AFTER.to_owned()], 2));
    reason_about("b.txt", refused);
    assert_eq!((different.texts(["real/b.txt"]), different.open_names().len()), ([BEFORE.to_owned()], 1));
    assert_eq!((in_document, open.texts(["real/b.txt"]), open.open_names().len()), (Ok(()), [AFTER.to_owned()], 2));
}

/// Covers RENAME-030: the language host and Rustide can spell the path of one file differently.
#[cfg(windows)]
#[test]
fn change_files_when_the_path_is_spelled_differently_should_find_the_document() {
    // Arrange
    let shell = shell();
    let spelled = shell.path("a.txt").to_string_lossy().to_uppercase().replace('\\', "/");

    // Act
    let outcome = shell.change_files(TITLE, vec![FileEdits { path: spelled, ..shell.edits_of("a.txt", ("old", "new")) }]);

    // Assert
    assert_eq!((outcome, shell.texts(["a.txt"]), shell.open_names().len()), (Ok(()), [AFTER.to_owned()], 1));
}

/// Whoever drops the task gives the change up: it is made in all files or in none, and what was opened for it is closed again.
#[test]
fn change_files_when_the_task_is_dropped_should_change_all_or_none() {
    let mut given_up_count = 0;
    for step_count in 0..200 {
        // Arrange
        let shell = shell();
        let started = shell.start_change(TITLE, edits(&shell, &NAMES));
        let has_more = (0..step_count).all(|_| shell.context.executor().tick());

        // Act
        drop::<StartedChange>(started);
        shell.context.run_until_parked();

        // Assert
        if shell.open_names() == ["a.txt"] {
            given_up_count += 1;
            assert_eq!(shell.texts(NAMES), ALL_BEFORE, "after {step_count} steps");
        } else {
            assert_eq!(shell.texts(NAMES), ALL_AFTER, "after {step_count} steps");
        }
        if !has_more {
            break;
        }
    }
    assert!(given_up_count > 1, "the change was never given up");
}

/// Covers the order of RENAME-032: whether an agent may use the files is asked before anything else, so that no other reason tells it something about them.
#[test]
fn change_files_when_an_agent_may_not_use_a_file_should_say_so_first() {
    // Arrange
    let shell = shell();
    let relative = FileEdits { path: "b.txt".to_owned(), ..shell.edits_of("b.txt", ("old", "new")) };
    let missing = file_edits(Path::new(&shell.path("gone.txt")), None, BEFORE, ("old", "new"));
    let agent = CommandOrigin::Agent(Some(AgentConnectionId::new(7)));

    for second in [relative, missing] {
        // Act
        let outcome = shell.change_files_for(agent, TITLE, vec![shell.edits_of("c.txt", ("old", "new")), second]);

        // Assert
        assert_eq!(outcome, Err(FileChangesError::Refused { refusal: OUTSIDE_REFUSAL.to_owned() }));
        assert_eq!(shell.open_names(), ["a.txt"]);
    }
}

/// Covers QUICKACT-030: whenever the connection of the agent ends before the change, the change is given up, also when the files are open for it already. None
/// is changed then, and what was opened is closed again.
#[test]
fn change_files_when_the_connection_of_the_agent_ends_should_change_all_or_none() {
    let connection = AgentConnectionId::new(7);
    let (mut given_up_count, mut open_count) = (0, 0);
    for step_count in 0..200 {
        // Arrange
        let shell = shell();
        let folder = shell.path("a.txt").with_file_name("");
        shell.context.update(|app| AgentFolders::give(app, connection, vec![FolderPlace::new(&folder).follow()]));
        let started = shell.start_change_for(CommandOrigin::Agent(Some(connection)), TITLE, edits(&shell, &NAMES));
        let has_more = (0..step_count).all(|_| shell.context.executor().tick());
        let is_open = shell.open_names().len() > 1;

        // Act
        shell.context.update(|app| AgentConnections::end(app, connection));
        shell.context.run_until_parked();

        // Assert
        if started.outcome() == Some(Ok(())) {
            assert_eq!(shell.texts(NAMES), ALL_AFTER, "after {step_count} steps");
        } else {
            given_up_count += 1;
            open_count += usize::from(is_open);
            assert_eq!(started.outcome(), Some(Err(FileChangesError::GivenUp)), "after {step_count} steps");
            assert_eq!((shell.texts(NAMES), shell.open_names()), (ALL_BEFORE.map(str::to_owned), vec!["a.txt".to_owned()]), "after {step_count} steps");
        }
        if !has_more {
            break;
        }
    }
    assert!(open_count > 0, "{given_up_count} were given up, none of them with open files");
}
