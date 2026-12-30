//! Integration tests for [`GlobalActions::change_files`](rustide_user_interface::GlobalActions::change_files): a change of several files that is made in all of
//! them or in none (specs/editor/rename.md, RENAME-030 to RENAME-033; specs/editor/quick-actions.md, QUICKACT-012 and QUICKACT-028), and of
//! [`GlobalActions::change_and_write_files`](rustide_user_interface::GlobalActions::change_and_write_files), which writes the files that are not open.

use std::{fs, path::Path};

use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_host_protocol::{DocumentChange, FileEdits, Utf16Offset};
use rustide_testkit::link_folder;
use rustide_text::TextEncoding;
use rustide_user_interface::{
    AgentConnections, AgentFolders, CHANGE_CLOSED_FILES, FileChangesError, FilesInChange, FolderPlace, LanguageHost, OUTSIDE_REFUSAL, SystemEncoding,
    UndoDirection,
    fixtures::{expect_other_threads, switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
    permission_refusal,
};
use rustide_workspace::fixtures::FakeLanguageHost;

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

/// What a change is called that writes the files that are not open.
const RENAME: &str = "Rename 'old' to 'new'";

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

/// Returns what changes the files `names` of `shell` on disk and in the editor.
fn write(shell: &GlobalShell, names: &[&str]) -> Result<(), FileChangesError> {
    shell.change_and_write_files(RENAME, edits(shell, names))
}

/// Returns the texts of the files [`NAMES`] of `shell` on disk.
fn texts_on_disk(shell: &GlobalShell) -> [String; 3] {
    NAMES.map(|name| shell.on_disk(name))
}

/// Covers RENAME-019 and RENAME-032: open documents are changed and stay unsaved, all other files are written, and none is opened.
#[test]
fn change_and_write_files_when_some_are_closed_should_write_them_and_open_none() {
    // Arrange
    let shell = shell();

    // Act
    let outcome = write(&shell, &["a.txt", "b.txt", "c.txt", "d.bin"]);

    // Assert
    assert_eq!((outcome, shell.texts(NAMES)), (Ok(()), ALL_AFTER.map(str::to_owned)));
    assert_eq!((texts_on_disk(&shell), shell.on_disk("d.bin")), ([BEFORE, AFTER, AFTER].map(str::to_owned), AFTER.to_owned()));
    assert!(shell.entry("a.txt").is_some_and(|entry| shell.context.read(|app| entry.is_dirty(app))), "the document was saved");
    assert_eq!(shell.open_names(), ["a.txt"]);
}

/// Covers RENAME-034: files that are not open are written for an agent only with the permission Change Closed Files. Without it, or once MCP is off, nothing
/// changes at all. Open documents alone need none.
#[test]
fn change_and_write_files_when_an_agent_wants_it_should_need_the_permission_for_closed_files() {
    let connection = AgentConnectionId::new(7);
    let without = permission_refusal(&CHANGE_CLOSED_FILES);
    let off = "This did not run. MCP was switched off meanwhile.".to_owned();
    let cases = [
        ("a closed file without the permission", true, false, &NAMES[..], Some(without)),
        ("a closed file with the permission", true, true, &NAMES[..], None),
        ("an open file without the permission", true, false, &NAMES[..1], None),
        ("a closed file while MCP is off", false, true, &NAMES[..], Some(off)),
    ];
    for (case, is_mcp_on, is_permitted, names, refusal) in cases {
        // Arrange
        let shell = shell();
        let folder = shell.path("a.txt").with_file_name("");
        shell.context.update(|app| {
            AgentFolders::give(app, connection, vec![FolderPlace::new(&folder).follow()]);
            switch_mcp(app, is_mcp_on);
            switch_agent_permissions_on(app, if is_permitted { &[CHANGE_CLOSED_FILES.name] } else { &[] });
        });

        // Act
        let started = shell.start_writing_for(CommandOrigin::Agent(Some(connection)), RENAME, edits(&shell, names));
        shell.context.run_until_parked();

        // Assert
        let changed = NAMES.map(|name| if refusal.is_none() && names.contains(&name) { AFTER } else { BEFORE }.to_owned());
        assert_eq!(started.outcome(), Some(refusal.map_or(Ok(()), |refusal| Err(FileChangesError::Refused { refusal }))), "case: {case}");
        assert_eq!(shell.texts(NAMES), changed, "case: {case}");
    }
}

/// Covers RENAME-034: a permission that the user switches off while the files are read holds for the files too: whenever it goes, all is changed or nothing.
#[test]
fn change_and_write_files_when_the_permission_goes_meanwhile_should_change_all_or_none() {
    let connection = AgentConnectionId::new(7);
    let mut refused_count = 0;
    for step_count in 0..200 {
        // Arrange
        let shell = shell();
        let folder = shell.path("a.txt").with_file_name("");
        shell.context.update(|app| {
            AgentFolders::give(app, connection, vec![FolderPlace::new(&folder).follow()]);
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &[CHANGE_CLOSED_FILES.name]);
        });
        let started = shell.start_writing_for(CommandOrigin::Agent(Some(connection)), RENAME, edits(&shell, &NAMES));
        let has_more = (0..step_count).all(|_| shell.context.executor().tick());

        // Act
        shell.context.update(|app| switch_agent_permissions_off(app, &[CHANGE_CLOSED_FILES.name]));
        shell.context.run_until_parked();

        // Assert
        if started.outcome() == Some(Ok(())) {
            assert_eq!(shell.texts(NAMES), ALL_AFTER, "after {step_count} steps");
        } else {
            refused_count += 1;
            let refusal = permission_refusal(&CHANGE_CLOSED_FILES);
            assert_eq!(started.outcome(), Some(Err(FileChangesError::Refused { refusal })), "after {step_count} steps");
            assert_eq!((shell.texts(NAMES), texts_on_disk(&shell)), (ALL_BEFORE.map(str::to_owned), ALL_BEFORE.map(str::to_owned)), "after {step_count} steps");
        }
        if !has_more {
            break;
        }
    }
    assert!(refused_count > 1, "it was never refused after the work had begun");
}

/// Covers RENAME-034 and MCPOPTIONS-041: when the permission goes, or MCP, while no file is written yet, none is written any more, however long the threads
/// that write wait for their turn, and the agent is told what is off.
#[test]
fn change_and_write_files_when_the_permission_goes_before_the_first_file_should_write_none() {
    let connection = AgentConnectionId::new(7);
    let off = "This did not run. MCP was switched off meanwhile.".to_owned();
    for (is_mcp_lost, refusal) in [(false, permission_refusal(&CHANGE_CLOSED_FILES)), (true, off)] {
        for step_count in 0..200 {
            // Arrange
            let shell = shell();
            let folder = shell.path("a.txt").with_file_name("");
            shell.context.update(|app| {
                AgentFolders::give(app, connection, vec![FolderPlace::new(&folder).follow()]);
                switch_mcp(app, true);
                switch_agent_permissions_on(app, &[CHANGE_CLOSED_FILES.name]);
            });
            let started = shell.start_writing_for(CommandOrigin::Agent(Some(connection)), RENAME, edits(&shell, &NAMES));
            (0..step_count).all(|_| shell.context.executor().tick());
            if texts_on_disk(&shell) != ALL_BEFORE {
                break;
            }

            // Act
            shell.context.update(|app| if is_mcp_lost { switch_mcp(app, false) } else { switch_agent_permissions_off(app, &[CHANGE_CLOSED_FILES.name]) });
            shell.context.run_until_parked();

            // Assert
            let case = format!("MCP is lost: {is_mcp_lost}, after {step_count} steps");
            assert_eq!(started.outcome(), Some(Err(FileChangesError::Refused { refusal: refusal.clone() })), "{case}");
            assert_eq!((shell.texts(NAMES), texts_on_disk(&shell)), (ALL_BEFORE.map(str::to_owned), ALL_BEFORE.map(str::to_owned)), "{case}");
        }
    }
}

/// Covers RENAME-022, UNDOREDO-046 and UNDOREDO-048: one undo or redo goes through open and closed files at once, from the document or from anywhere.
#[test]
fn change_and_write_files_when_undone_and_redone_should_go_through_open_and_closed_files() {
    for (undo, redo) in [("edit.undo", "edit.redo"), (UNDO_GLOBAL, REDO_GLOBAL)] {
        // Arrange
        let shell = shell();
        assert_eq!(write(&shell, &NAMES), Ok(()), "{undo}");
        assert_eq!(shell.state_at("shell.undo-steps", "/globalAction"), RENAME, "{undo}");

        // Act
        shell.run(undo, &[]);
        let undone = (shell.texts(NAMES), texts_on_disk(&shell), shell.global_enabled());
        shell.run(redo, &[]);
        let redone = (shell.texts(NAMES), texts_on_disk(&shell), shell.global_enabled());

        // Assert
        assert_eq!(undone, (ALL_BEFORE.map(str::to_owned), ALL_BEFORE.map(str::to_owned), (false, true)), "{undo}");
        assert_eq!(redone, (ALL_AFTER.map(str::to_owned), [BEFORE, AFTER, AFTER].map(str::to_owned), (true, false)), "{redo}");
    }
}

/// Covers RENAME-022: a change of one closed file can be taken back too, since no document has a step for it.
#[test]
fn change_and_write_files_when_there_is_one_closed_file_should_be_undone_by_the_global_command() {
    // Arrange
    let shell = shell();

    // Act
    let outcome = write(&shell, &["b.txt"]);
    let written = shell.on_disk("b.txt");
    shell.run(UNDO_GLOBAL, &[]);

    // Assert
    assert_eq!((outcome, written, shell.on_disk("b.txt")), (Ok(()), AFTER.to_owned(), BEFORE.to_owned()));
}

/// Covers RENAME-032: a closed file keeps its encoding, its signature and its line ends, also when the change is undone.
#[test]
fn change_and_write_files_when_encodings_differ_should_keep_every_other_byte() {
    // Arrange
    let shell = GlobalShell::new(&[("a.txt", BEFORE)]).expect("the shell can be set up");
    shell.context.update(|app| SystemEncoding::set(app, TextEncoding::of_code_page(1252)));
    let western = TextEncoding::of_code_page(1252);
    let encodings = [TextEncoding::Utf8, TextEncoding::Utf8WithByteOrderMark, TextEncoding::Utf16LittleEndian, TextEncoding::Utf16BigEndian, western];
    let (before, after) = ("caf\u{e9}\r\nold\nend\r", "caf\u{e9}\r\nn\u{fc}w\nend\r");

    for encoding in encodings {
        let path = shell.path("closed.txt");
        fs::write(&path, encoding.encode(before)).expect("the file can be written");

        // Act
        let outcome = shell.change_and_write_files(RENAME, vec![file_edits(&path, None, before, ("old", "n\u{fc}w"))]);
        let written = fs::read(&path).expect("the file is there");
        shell.run(UNDO_GLOBAL, &[]);

        // Assert
        assert_eq!((outcome, written), (Ok(()), encoding.encode(after)), "{encoding:?}");
        assert_eq!(fs::read(&path).ok(), Some(encoding.encode(before)), "{encoding:?}");
    }
}

/// Covers RENAME-032: when one file does not fit or cannot be written, nothing is changed anywhere, and the file is named with the reason.
#[test]
fn change_and_write_files_when_one_file_does_not_fit_should_change_none() {
    // Arrange
    let shell = shell();
    shell.context.update(|app| SystemEncoding::set(app, TextEncoding::of_code_page(1252)));
    let good = |name: &str| shell.edits_of(name, ("old", "new"));
    let at = |name: &str, text: &str, new: &str| file_edits(&shell.path(name), None, text, ("old", new));
    fs::File::create(shell.path("large.txt")).and_then(|file| file.set_len(64 * 1024 * 1024 + 1)).expect("the file can be made");
    fs::write(shell.path("binary.txt"), b"old \0\xff").expect("the file can be made");
    fs::write(shell.path("western.txt"), b"old \xe9").expect("the file can be made");
    fs::write(shell.path("protected.txt"), BEFORE).expect("the file can be made");
    set_write_protection(&shell.path("protected.txt"), true);
    let growing = "x".repeat(64 * 1024 * 1024);
    let cases = [
        ("another text on disk", "c.txt", at("c.txt", "old words", "new"), "has changed since it was searched"),
        ("an earlier version", "a.txt", FileEdits { version: good("a.txt").version.map(|version| version + 1), ..good("a.txt") }, "has changed"),
        ("a document that is closed", "c.txt", FileEdits { version: Some(0), text_hash: None, ..good("c.txt") }, "was closed"),
        ("a file that is gone", "gone.txt", at("gone.txt", BEFORE, "new"), "cannot be read"),
        ("a folder", "folder.txt", at("folder.txt", BEFORE, "new"), "cannot be"),
        ("a file that is no text", "binary.txt", at("binary.txt", BEFORE, "new"), "cannot be read"),
        ("a file that is too large", "large.txt", at("large.txt", BEFORE, "new"), "64 MB"),
        ("a file that would be too large", "c.txt", at("c.txt", BEFORE, &growing), "64 MB"),
        ("a character that the encoding lacks", "western.txt", at("western.txt", "old \u{e9}", "\u{4e2d}"), "cannot be written"),
        ("a protected file", "protected.txt", good("protected.txt"), "is write-protected"),
    ];
    fs::create_dir_all(shell.path("folder.txt")).expect("the folder can be made");

    for (case, name, edits_of_it, expected) in cases {
        // Act
        let outcome = shell.change_and_write_files(RENAME, vec![good("b.txt"), edits_of_it]);

        // Assert
        let reason = reason_about(name, outcome);
        assert!(reason.contains(expected), "case: {case}: {reason}");
        assert_eq!((shell.texts(NAMES), texts_on_disk(&shell)), (ALL_BEFORE.map(str::to_owned), ALL_BEFORE.map(str::to_owned)), "case: {case}");
        assert_eq!((shell.open_names(), shell.global_enabled()), (vec!["a.txt".to_owned()], (false, false)), "case: {case}");
    }
    set_write_protection(&shell.path("protected.txt"), false);
}

/// Protects the file at `path` against writing, or ends that.
///
/// # Panics
///
/// Panics when that is not possible, which makes the test fail.
#[expect(clippy::expect_used, reason = "a file that cannot be protected must fail the test")]
fn set_write_protection(path: &Path, is_protected: bool) {
    let mut permissions = fs::metadata(path).expect("the file is there").permissions();
    permissions.set_readonly(is_protected);
    fs::set_permissions(path, permissions).expect("the file can be protected");
}

/// Covers RENAME-032: when a program holds a file so that it cannot be replaced, those written before it are put back.
#[cfg(windows)]
#[test]
fn change_and_write_files_when_a_program_holds_a_file_should_put_the_others_back() {
    use std::os::windows::fs::OpenOptionsExt as _;

    // Reading and writing, which lets others open the file but not replace it, and nothing at all.
    for shared in [3, 0] {
        // Arrange
        let shell = shell();
        let files = edits(&shell, &NAMES);
        let held = fs::File::options().read(true).share_mode(shared).open(shell.path("c.txt")).expect("the file can be opened");

        // Act
        let outcome = shell.change_and_write_files(RENAME, files.clone());
        let on_disk = shell.on_disk("b.txt");
        drop(held);

        // Assert
        reason_about("c.txt", outcome);
        assert_eq!((on_disk, shell.texts(NAMES)), (BEFORE.to_owned(), ALL_BEFORE.map(str::to_owned)), "shared: {shared}");
        assert_eq!(shell.change_and_write_files(RENAME, files), Ok(()), "shared: {shared}");
    }
}

/// Covers UNDOREDO-052: when a program holds a file so that it cannot be replaced, undo takes the change back in no file, and can be tried again.
#[cfg(windows)]
#[test]
fn change_and_write_files_when_a_program_holds_a_file_at_undo_should_be_undone_nowhere() {
    use std::os::windows::fs::OpenOptionsExt as _;

    // Arrange
    let shell = shell();
    assert_eq!(write(&shell, &NAMES), Ok(()));
    let held = fs::File::options().read(true).share_mode(3).open(shell.path("c.txt")).expect("the file can be opened");

    // Act
    shell.run(UNDO_GLOBAL, &[]);
    let (status, refused) = (shell.status(), shell.texts(NAMES));
    drop(held);
    shell.run(UNDO_GLOBAL, &[]);

    // Assert
    assert!(status.contains("c.txt") && !status.contains("put back"), "{status}");
    assert_eq!((refused, shell.texts(NAMES)), (ALL_AFTER.map(str::to_owned), ALL_BEFORE.map(str::to_owned)));
}

/// Covers RENAME-032: whenever another program writes one of the files meanwhile, its text is never lost, and the others are changed all or none.
#[test]
fn change_and_write_files_when_another_program_writes_a_file_meanwhile_should_keep_its_text() {
    let (mut changed_count, mut refused_count) = (0, 0);
    for step_count in 0..200 {
        // Arrange
        let shell = shell();
        let started = shell.start_writing_for(CommandOrigin::User, RENAME, edits(&shell, &NAMES));
        let has_more = (0..step_count).all(|_| shell.context.executor().tick());
        fs::write(shell.path("c.txt"), "their text").expect("the file can be written");

        // Act
        shell.context.run_until_parked();

        // Assert
        assert_eq!(shell.on_disk("c.txt"), "their text", "after {step_count} steps");
        let others = shell.texts(["a.txt", "b.txt"]);
        if started.outcome() == Some(Ok(())) {
            changed_count += 1;
            assert_eq!(others, [AFTER; 2], "after {step_count} steps");
        } else {
            refused_count += 1;
            reason_about("c.txt", started.outcome().expect("the change has ended"));
            assert_eq!(others, [BEFORE; 2], "after {step_count} steps");
        }
        if !has_more {
            break;
        }
    }
    assert!(changed_count > 0 && refused_count > 1, "{changed_count} went through and {refused_count} did not");
}

/// Covers RENAME-032 and UNDOREDO-057: whenever an open document is edited or closed meanwhile, either all files have the change, on disk too, or none has.
#[test]
fn change_and_write_files_when_a_document_is_edited_or_closed_meanwhile_should_change_all_or_none() {
    for is_closed in [false, true] {
        let (mut changed_count, mut put_back_count) = (0, 0);
        for step_count in 0..200 {
            // Arrange
            let shell = shell();
            let started = shell.start_writing_for(CommandOrigin::User, RENAME, edits(&shell, &NAMES));
            let has_more = (0..step_count).all(|_| shell.context.executor().tick());
            let was_written = shell.on_disk("c.txt") == AFTER;
            if is_closed && !shell.entry("a.txt").is_some_and(|entry| shell.context.read(|app| entry.is_dirty(app))) {
                shell.start_for(CommandOrigin::User, "window.close-document", &[("path", &shell.path("a.txt").to_string_lossy())]);
            } else {
                shell.type_at_start("a.txt", "typed ");
            }

            // Act
            shell.context.run_until_parked();

            // Assert
            if started.outcome() == Some(Ok(())) {
                changed_count += 1;
                assert_eq!(texts_on_disk(&shell), [BEFORE, AFTER, AFTER], "after {step_count} steps");
            } else {
                put_back_count += usize::from(was_written);
                reason_about("a.txt", started.outcome().expect("the change has ended"));
                assert_eq!(texts_on_disk(&shell), ALL_BEFORE, "after {step_count} steps");
                assert_eq!(shell.global_enabled(), (false, false), "after {step_count} steps");
            }
            if !has_more {
                break;
            }
        }
        assert!(changed_count > 0 && put_back_count > 0, "closed: {is_closed}: {changed_count} went through, {put_back_count} were put back");
    }
}

/// Covers RENAME-032: when an open document refuses its part, the files on disk are put back too.
#[test]
fn change_and_write_files_when_a_document_refuses_should_put_the_files_back() {
    // Arrange
    let shell = GlobalShell::new(&[("a.txt", BEFORE), ("b.txt", BEFORE), ("refusing.txt", BEFORE)]).expect("the shell can be set up");
    shell.open("a.txt");
    shell.open("refusing.txt");
    let names = ["a.txt", "b.txt", "refusing.txt"];

    // Act
    let outcome = write(&shell, &names);

    // Assert
    reason_about("refusing.txt", outcome);
    assert_eq!((shell.texts(names), shell.on_disk("b.txt")), (ALL_BEFORE.map(str::to_owned), BEFORE.to_owned()));
}

/// Covers RENAME-032: a file that another program has written since cannot be put back. Its text stays, the others are put back, and the message names it.
#[test]
fn change_and_write_files_when_a_file_cannot_be_put_back_should_name_it_too() {
    // Arrange
    let shell = shell();
    let started = shell.start_writing_for(CommandOrigin::User, RENAME, edits(&shell, &NAMES));
    while [shell.on_disk("b.txt"), shell.on_disk("c.txt")] != [AFTER; 2] {
        assert!(shell.context.executor().tick(), "the file was never written");
    }
    fs::write(shell.path("b.txt"), "their text").expect("the file can be written");
    shell.type_at_start("a.txt", "typed ");

    // Act
    shell.context.run_until_parked();

    // Assert
    let error = started.outcome().and_then(Result::err).expect("the change was stopped");
    let message = error.to_string();
    let FileChangesError::NotPutBack { cause, left } = error else { panic!("no file was left: {message}") };
    reason_about("a.txt", Err(*cause));
    assert_eq!(left.iter().map(|file| file.path.as_path()).collect::<Vec<_>>(), [shell.path("b.txt")]);
    assert!(message.contains("'a.txt'") && message.contains("'b.txt'"), "{message}");
    assert_eq!(texts_on_disk(&shell), [BEFORE, "their text", BEFORE]);
}

/// Covers RENAME-032: a file that something else in Rustide has in hand stops the change.
#[test]
fn change_and_write_files_when_another_change_has_a_file_should_change_none() {
    // Arrange
    let shell = shell();
    let files = shell.context.update(FilesInChange::of);
    let hold = files.try_hold([shell.path("c.txt").canonicalize().expect("the file is there").as_path()]).expect("nobody has the file");

    // Act
    let refused = write(&shell, &NAMES);
    let on_disk = texts_on_disk(&shell);
    drop(hold);
    let made = write(&shell, &NAMES);

    // Assert
    assert!(reason_about("c.txt", refused).contains("being changed"));
    assert_eq!((on_disk, made), (ALL_BEFORE.map(str::to_owned), Ok(())));
}

/// Covers RENAME-032: while the files are written nobody else in Rustide has them, neither an editor nor another change, and afterwards everybody can.
#[test]
fn change_and_write_files_when_running_should_hold_the_files() {
    // Arrange
    let shell = shell();
    let files_in_change = shell.context.update(FilesInChange::of);
    let real_path = shell.path("b.txt").canonicalize().expect("the file is there");
    let started = shell.start_writing_for(CommandOrigin::User, RENAME, edits(&shell, &NAMES));
    while shell.on_disk("b.txt") != AFTER {
        assert!(shell.context.executor().tick(), "the file was never written");
    }

    // Act
    let is_held = files_in_change.try_hold([real_path.as_path()]).is_err();
    shell.context.run_until_parked();

    // Assert
    assert!(is_held, "somebody else could have the file");
    assert_eq!(started.outcome(), Some(Ok(())));
    assert!(files_in_change.try_hold([real_path.as_path()]).is_ok(), "the file is still held");
}

/// Covers RENAME-032: whoever drops the task gives the change up, and what was written is put back.
#[test]
fn change_and_write_files_when_the_task_is_dropped_should_change_all_or_none() {
    let mut put_back_count = 0;
    for step_count in 0..200 {
        // Arrange
        let shell = shell();
        let started = shell.start_writing_for(CommandOrigin::User, RENAME, edits(&shell, &NAMES));
        let has_more = (0..step_count).all(|_| shell.context.executor().tick());
        let was_written = shell.on_disk("c.txt") == AFTER;

        // Act
        drop::<StartedChange>(started);
        shell.context.run_until_parked();

        // Assert
        let texts = shell.texts(NAMES);
        assert!(texts == ALL_BEFORE || texts == ALL_AFTER, "after {step_count} steps: {texts:?}");
        put_back_count += usize::from(was_written && texts == ALL_BEFORE);
        if !has_more {
            break;
        }
    }
    assert!(put_back_count > 0, "nothing was ever put back");
}

/// Covers RENAME-032: there may be more closed files than a change opens at most.
#[test]
fn change_and_write_files_when_there_are_many_files_should_write_all() {
    // Arrange
    let names: Vec<String> = (0..150).map(|number| format!("{number}.txt")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), BEFORE)).collect();
    let shell = GlobalShell::new(&files).expect("the shell can be set up");
    let all: Vec<&str> = names.iter().map(String::as_str).collect();

    // Act
    let outcome = write(&shell, &all);
    let written_count = names.iter().filter(|name| shell.on_disk(name) == AFTER).count();
    shell.run(UNDO_GLOBAL, &[]);

    // Assert
    assert_eq!((outcome, written_count, shell.open_names().len()), (Ok(()), 150, 0));
    assert!(names.iter().all(|name| shell.on_disk(name) == BEFORE), "a file was not put back");
}

/// Covers RENAME-032: a closed file that two paths lead to is written once when both have the same edits, and otherwise stops the change. One that is open by
/// the other path is changed in its document.
#[test]
fn change_and_write_files_when_two_paths_lead_to_a_file_should_change_it_once() {
    // Arrange
    let set_up = || {
        let shell = GlobalShell::new(&[("a.txt", BEFORE), ("real/b.txt", BEFORE)]).expect("the shell can be set up");
        link_folder(&shell.path("real"), &shell.path("link")).expect("the folder can be linked");
        shell
    };
    let paths = |shell: &GlobalShell, new: &str| vec![shell.edits_of("real/b.txt", ("old", "new")), shell.edits_of("link/b.txt", ("old", new))];
    let (same, different, open) = (set_up(), set_up(), set_up());
    let hash_only = open.edits_of("link/b.txt", ("old", "new"));
    open.open("real/b.txt");

    // Act
    let outcome = same.change_and_write_files(RENAME, paths(&same, "new"));
    let refused = different.change_and_write_files(RENAME, paths(&different, "newer"));
    let in_document = open.change_and_write_files(RENAME, vec![hash_only]);

    // Assert
    assert_eq!((outcome, same.on_disk("real/b.txt")), (Ok(()), AFTER.to_owned()));
    reason_about("b.txt", refused);
    assert_eq!(different.on_disk("real/b.txt"), BEFORE);
    assert_eq!((in_document, open.texts(["real/b.txt"]), open.on_disk("real/b.txt")), (Ok(()), [AFTER.to_owned()], BEFORE.to_owned()));
    assert_eq!(open.open_names().len(), 1);
}

/// Covers RENAME-030 and RENAME-032: the language host is told of the files that were written, and only of these.
#[test]
fn change_and_write_files_when_files_were_written_should_tell_the_language_host() {
    // Arrange
    let shell = shell();
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    expect_other_threads(&shell.context);
    let mut host = fake_host.start_with_workspace(&client).expect("the host starts");
    shell.context.update(|app| LanguageHost::set(app, client.clone()));

    // Act
    let outcome = write(&shell, &NAMES);

    // Assert
    assert_eq!(outcome, Ok(()));
    let mut told: Vec<String> = host.told_changes(&client).expect("the messages arrive").concat();
    told.sort();
    assert_eq!(told, ["b.txt", "c.txt"].map(|name| shell.path(name).to_string_lossy().into_owned()));
}

/// Covers RENAME-032: a file whose text stays the same is not written and does not belong to the action.
#[test]
fn change_and_write_files_when_nothing_changes_should_write_nothing() {
    // Arrange
    let shell = shell();
    let same = shell.edits_of("b.txt", ("old", "old"));
    set_write_protection(&shell.path("b.txt"), true);

    // Act
    let outcome = shell.change_and_write_files(RENAME, vec![same]);

    // Assert
    set_write_protection(&shell.path("b.txt"), false);
    assert_eq!((outcome, shell.on_disk("b.txt"), shell.global_enabled()), (Ok(()), BEFORE.to_owned(), (false, false)));
}
