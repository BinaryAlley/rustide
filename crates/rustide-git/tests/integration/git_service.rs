//! Integration tests for [`GitService`]: what its states show, and that they show the repository of the open solution.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_commands::{CommandError, CommandOutcome};
use rustide_git::{
    ChangeKind, ChangeSection, ChangedFile, CommitCounts, ConflictKind, FollowedBranch, GitMessage, GitService, GitServiceOptions, GitVersion,
    OngoingOperation, OngoingOperationKind, OperationStep, RepositoryPath, RepositoryReading,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides, TestRepository},
};
use rustide_platform::FolderWatch;
use rustide_testkit::Override;
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::git_shell::{GitShell, PAUSE, field};

/// Returns a changed file that was not renamed.
fn changed(path: &[u8], section: ChangeSection, kind: ChangeKind) -> ChangedFile {
    ChangedFile { path: RepositoryPath::from_bytes(path.to_vec()), old_path: None, section, kind }
}

/// Returns a file of `git.changed-files` as it should be.
fn row(path: &str, section: &str, letter: &str, old_path: Option<&str>, conflict: Option<&str>) -> Value {
    json!({ "path": path, "section": section, "letter": letter, "oldPath": old_path, "conflict": conflict })
}

/// Covers GITBASE-004, GITBASE-080 and GITBASE-086.
#[test]
fn create_when_no_solution_is_open_should_register_its_states_and_read_nothing() {
    // Act
    let shell = GitShell::new().expect("the service can be created");

    // Assert
    let ids: Vec<&str> = shell.context.read(StateRegistry::states).into_iter().map(|(id, _)| id).collect();
    let long: Vec<&str> = ids.iter().copied().filter(|id| shell.context.read(|app| StateRegistry::is_long(app, id))).collect();
    assert!(ids.contains(&"git.repository"), "states: {ids:?}");
    assert_eq!(long, ["git.changed-files"]);
    assert_eq!(field(&shell.repository(), "/status"), Some(json!("no-solution")));
    assert_eq!(field(&shell.repository(), "/name"), Some(Value::Null));
    assert_eq!(field(&shell.changed_files(0, 10), "/files"), Some(json!([])));
    assert!(shell.next_read().is_none(), "there is nothing to read");
}

/// Two services would read the same repository twice (GITBASE-010).
#[test]
fn create_when_there_is_a_service_already_should_fail() {
    // Arrange
    let shell = GitShell::new().expect("the service can be created");
    let (watch, events, _) = FolderWatch::with_reporter();
    let options = GitServiceOptions::new(Arc::new(shell.reader.clone())).with_folder_watch(watch, events);

    // Act
    let second = shell.context.update(|app| GitService::create(options, &shell.solution, &shell.documents, app).map(drop));

    // Assert
    assert!(matches!(&second, Err(CommandError::DuplicateId { .. })), "{second:?}");
}

/// Covers GITBASE-003 and GITCHANGES-011: the solution is there before the repository is, and not knowing is not shown as "no changes".
#[test]
fn open_when_the_repository_is_still_read_should_load_the_solution_and_say_that_it_reads() {
    // Arrange
    let mut shell = GitShell::new().expect("the service can be created");

    // Act
    shell.open_solution(Path::new("/work/Shop/src"));

    // Assert
    let read = shell.next_read().expect("the first read starts at once");
    let (is_open, is_loading) = shell.context.read(|app| (shell.solution.read(app).session().is_some(), shell.solution.read(app).is_loading()));
    assert_eq!(read.folder(), Path::new("/work/Shop/src"));
    assert_eq!((is_open, is_loading), (true, false));
    assert_eq!(field(&shell.repository(), "/status"), Some(json!("reading")));
    assert_eq!(field(&shell.repository(), "/isReading"), Some(json!(true)));
    assert_eq!(field(&shell.repository(), "/changedFileCount"), Some(Value::Null));
}

/// Covers GITBASE-004 and GITBASE-006.
#[test]
fn state_when_there_is_no_usable_repository_should_say_why() {
    // Arrange
    let version = |text| GitVersion::parse(text).expect("it is a version");
    let too_old = RepositoryReading::GitTooOld { installed: version("git version 2.10.2"), needed: version("git version 2.31.0") };
    let unreadable = RepositoryReading::Unreadable { message: GitMessage::from_output(b"fatal: detected dubious ownership") };
    let cases = [
        (RepositoryReading::NoRepository, "no-repository", [Value::Null, Value::Null, Value::Null]),
        (RepositoryReading::GitNotFound, "git-not-found", [Value::Null, Value::Null, Value::Null]),
        (too_old, "git-too-old", [json!("2.10.2"), json!("2.31.0"), Value::Null]),
        (unreadable, "unreadable", [Value::Null, Value::Null, json!("fatal: detected dubious ownership")]),
    ];

    for (reading, status, details) in cases {
        let mut shell = GitShell::new().expect("the service can be created");
        shell.open_solution(Path::new("/work/Shop"));

        // Act
        shell.answer_next(reading).expect("the read is wanted");

        // Assert
        let state = shell.repository();
        assert_eq!(field(&state, "/status"), Some(json!(status)));
        assert_eq!(["/installedVersion", "/neededVersion", "/problem"].map(|pointer| field(&state, pointer)), details.map(Some), "case: {status}");
        assert_eq!(field(&state, "/isReading"), Some(json!(false)), "case: {status}");
        assert_eq!(field(&state, "/branch"), Some(Value::Null), "case: {status}");
        assert_eq!(field(&shell.changed_files(0, 10), "/files"), Some(json!([])), "case: {status}");
    }
}

/// Covers GITBASE-001, GITBASE-010, GITBASE-081 and GITBAR-002: a file in two sections is one changed file.
#[test]
fn state_when_the_repository_is_ready_should_describe_it() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(PathBuf::from("/work/Shop")),
        branch: Override::Fixed(Some("feature/cart-total".to_owned())),
        commit: Override::Fixed(Some("1a2b3c4d5e6f".to_owned())),
        followed_branch: Override::Fixed(Some(FollowedBranch { name: "origin/feature/cart-total".to_owned(), is_gone: false })),
        commit_counts: Override::Fixed(Some(CommitCounts { outgoing: 120, incoming: 3 })),
        files: Override::Fixed(vec![
            changed(b"a.txt", ChangeSection::Staged, ChangeKind::Modified),
            changed(b"a.txt", ChangeSection::Changes, ChangeKind::Modified),
            changed(b"b.txt", ChangeSection::Changes, ChangeKind::Added),
        ]),
        ..RepositorySnapshotOverrides::default()
    });

    // Act
    let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");

    // Assert
    let state = shell.repository();
    let expected = [
        ("/status", json!("ready")),
        ("/problem", Value::Null),
        ("/name", json!("Shop")),
        ("/topFolder", json!("/work/Shop")),
        ("/branch", json!("feature/cart-total")),
        ("/commit", json!("1a2b3c4d5e6f")),
        ("/followedBranch", json!({ "name": "origin/feature/cart-total", "isGone": false })),
        ("/outgoingCount", json!(120)),
        ("/incomingCount", json!(3)),
        ("/ongoingOperation", Value::Null),
        ("/fileCounts", json!({ "unmerged": 0, "staged": 1, "changes": 2 })),
        ("/changedFileCount", json!(2)),
        ("/isReading", json!(false)),
    ];
    for (pointer, value) in expected {
        assert_eq!(field(&state, pointer), Some(value), "field: {pointer}");
    }
}

/// Covers GITBASE-081 and GITCONFLICT-050, and GITCHANGES-022 for a repository without remotes.
#[test]
fn state_when_an_operation_is_in_progress_should_name_its_step_and_sides() {
    // Arrange
    let conflict = || vec![changed(b"a.txt", ChangeSection::Unmerged, ChangeKind::InConflict(ConflictKind::BothModified))];
    let step = Some(OperationStep { number: 2, count: 5 });
    let cases = [
        (OngoingOperationKind::Merge, None, conflict(), json!(["merge", null, null, true])),
        (OngoingOperationKind::Merge, None, Vec::new(), json!(["merge", null, null, false])),
        (OngoingOperationKind::Rebase, step, conflict(), json!(["rebase", 2, 5, true])),
        (OngoingOperationKind::CherryPick, None, Vec::new(), json!(["cherry-pick", null, null, false])),
        (OngoingOperationKind::Revert, None, Vec::new(), json!(["revert", null, null, false])),
    ];
    let mut snapshot_fixture = RepositorySnapshotFixture::default();

    for (kind, operation_step, files, expected) in cases {
        let operation = OngoingOperation { kind, step: operation_step, current: "topic".to_owned(), incoming: "main".to_owned() };
        let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
            ongoing_operation: Override::Fixed(Some(operation)),
            files: Override::Fixed(files),
            commit_counts: Override::Fixed(None),
            ..RepositorySnapshotOverrides::default()
        });

        // Act
        let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");

        // Assert
        let state = shell.repository();
        let shown = ["kind", "step", "stepCount", "hasConflicts"].map(|name| field(&state, &format!("/ongoingOperation/{name}")));
        let sides = ["current", "incoming"].map(|name| field(&state, &format!("/ongoingOperation/{name}")));
        assert!(shown.iter().all(Option::is_some), "state: {state}");
        assert_eq!(json!(shown), expected);
        assert_eq!(sides, [Some(json!("topic")), Some(json!("main"))], "case: {expected}");
        assert_eq!(["/outgoingCount", "/incomingCount"].map(|pointer| field(&state, pointer)), [Some(Value::Null), Some(Value::Null)]);
    }
}

/// Covers GITCHANGES-092, GITCHANGES-049, GITCONFLICT-011, GITBASE-090 and GITBASE-092.
#[test]
fn changed_files_when_there_are_all_kinds_should_list_them_with_their_letters() {
    // Arrange
    let from = |name: &[u8]| Some(RepositoryPath::from_bytes(name.to_vec()));
    let conflicts = [
        (ConflictKind::BothModified, "both modified"),
        (ConflictKind::BothAdded, "both added"),
        (ConflictKind::BothDeleted, "both deleted"),
        (ConflictKind::DeletedByIncoming, "deleted by incoming"),
        (ConflictKind::DeletedByCurrent, "deleted by current"),
        (ConflictKind::AddedByCurrent, "added by current"),
        (ConflictKind::AddedByIncoming, "added by incoming"),
    ];
    let mut files = vec![
        changed(b"a.txt", ChangeSection::Staged, ChangeKind::Modified),
        changed(b"a.txt", ChangeSection::Changes, ChangeKind::Deleted),
        ChangedFile { old_path: from(b"old.txt"), ..changed(b"b.txt", ChangeSection::Staged, ChangeKind::Renamed) },
        ChangedFile { old_path: from(b"source.txt"), ..changed(b"c.txt", ChangeSection::Staged, ChangeKind::Copied) },
        changed(b"caf\xe9.txt", ChangeSection::Changes, ChangeKind::Added),
    ];
    files.extend(conflicts.map(|(kind, name)| changed(name.as_bytes(), ChangeSection::Unmerged, ChangeKind::InConflict(kind))));
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides { files: Override::Fixed(files), ..RepositorySnapshotOverrides::default() });

    // Act
    let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");

    // Assert
    let mut expected = vec![
        row("a.txt", "staged", "M", None, None),
        row("a.txt", "changes", "D", None, None),
        row("b.txt", "staged", "R", Some("old.txt"), None),
        row("c.txt", "staged", "A", Some("source.txt"), None),
        row("\"caf\\351.txt\"", "changes", "A", None, None),
    ];
    expected.extend(conflicts.map(|(_, name)| row(name, "unmerged", "C", None, Some(name))));
    let state = shell.changed_files(0, 100);
    assert_eq!(field(&state, "/files"), Some(Value::Array(expected)));
    assert!(field(&state, "/stateNumber").is_some(), "state: {state}");
    assert_eq!(field(&state, "/stateNumber"), field(&shell.repository(), "/stateNumber"), "parts of different states must not be mixed");
}

/// Covers GITBASE-020, LONGSTATE-012, LONGSTATE-013 and LONGSTATE-020.
#[test]
fn changed_files_when_there_are_100_000_should_return_the_part_that_was_asked_for() {
    // Arrange
    let count = 100_000;
    let name = |number: usize| format!("folder/{number:06}.txt");
    let files = (0..count).map(|number| changed(name(number).as_bytes(), ChangeSection::Changes, ChangeKind::Modified)).collect();
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides { files: Override::Fixed(files), ..RepositorySnapshotOverrides::default() });
    let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let cases = [(0, 2, vec![0, 1]), (99_999, 5, vec![99_999]), (count, 5, Vec::new()), (usize::MAX, 5, Vec::new()), (3, 0, Vec::new())];

    for (start, asked, expected) in cases {
        // Act
        let state = shell.changed_files(start, asked);

        // Assert
        let paths: Vec<Value> = state.pointer("/files").and_then(Value::as_array).into_iter().flatten().filter_map(|file| field(file, "/path")).collect();
        let expected_paths: Vec<Value> = expected.into_iter().map(|number| json!(name(number))).collect();
        assert_eq!(paths, expected_paths, "case: {asked} from {start}");
        assert_eq!(field(&state, "/fileCount"), Some(json!(count)), "case: {asked} from {start}");
        assert_eq!(field(&state, "/firstFile"), Some(json!(start)), "case: {asked} from {start}");
    }
    assert_eq!(field(&shell.repository(), "/changedFileCount"), Some(json!(count)));
}

/// Covers GITBASE-014 and GITBASE-015: the old state stays while the new one is read.
#[test]
fn refresh_when_a_repository_is_shown_should_keep_its_state_until_the_new_one_is_there() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let before = snapshot_fixture.create();
    let after = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(before.top_folder.clone()),
        branch: Override::Fixed(Some("another".to_owned())),
        ..RepositorySnapshotOverrides::default()
    });
    let mut shell = GitShell::with_snapshot(&before).expect("the repository is read");
    let files_before = shell.changed_files(0, 100);

    // Act
    let outcome = shell.refresh();

    // Assert
    let while_reading = shell.repository();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(field(&while_reading, "/isReading"), Some(json!(true)));
    assert_eq!(field(&while_reading, "/status"), Some(json!("ready")));
    assert_eq!(field(&while_reading, "/branch"), Some(json!(before.branch)));
    assert_eq!(shell.changed_files(0, 100), files_before);
    shell.answer_next(RepositoryReading::Ready(Box::new(after))).expect("the read is wanted");
    assert_eq!(field(&shell.repository(), "/branch"), Some(json!("another")));
    assert_eq!(field(&shell.repository(), "/isReading"), Some(json!(false)));
}

/// A command that does nothing must not look like it worked (AGENTS.md rule 30).
#[test]
fn refresh_when_no_solution_is_open_should_not_claim_that_it_read() {
    // Arrange
    let mut shell = GitShell::new().expect("the service can be created");

    // Act
    let outcome = shell.refresh();

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{outcome:?}");
    assert!(shell.next_read().is_none(), "there is nothing to read");
}

/// Covers GITBASE-094: an agent that sees the same number knows that nothing has changed.
#[test]
fn state_number_when_read_again_should_grow_only_when_something_changed() {
    // Arrange
    let number = |shell: &GitShell| field(&shell.repository(), "/stateNumber").and_then(|value| value.as_u64());
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let first = snapshot_fixture.create();
    let second = snapshot_fixture.create();
    let mut shell = GitShell::with_snapshot(&first).expect("the repository is read");
    let initial = number(&shell);

    // Act
    shell.refresh();
    let while_reading = number(&shell);
    shell.answer_next(RepositoryReading::Ready(Box::new(first))).expect("the read is wanted");
    let after_the_same = number(&shell);
    shell.refresh();
    shell.answer_next(RepositoryReading::Ready(Box::new(second))).expect("the read is wanted");
    let after_another = number(&shell);
    shell.close_solution();
    let after_closing = number(&shell);

    // Assert
    assert!(initial.is_some(), "{}", shell.repository());
    assert_eq!([while_reading, after_the_same], [initial, initial]);
    assert!(after_another > initial, "{after_another:?} follows {initial:?}");
    assert!(after_closing > after_another, "{after_closing:?} follows {after_another:?}");
}

/// Covers GITBASE-015 and the edge case of a solution that is closed while a read runs.
#[test]
fn close_when_a_read_runs_should_end_it_and_drop_its_result() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let mut shell = GitShell::with_snapshot(&snapshot_fixture.create()).expect("the repository is read");
    shell.refresh();
    let read = shell.next_read().expect("a read was started");

    // Act
    shell.close_solution();

    // Assert
    let was_unwanted = read.is_unwanted();
    let _is_wanted = read.answer(RepositoryReading::Ready(Box::new(snapshot_fixture.create())));
    shell.pass(PAUSE);
    assert!(was_unwanted);
    assert_eq!(field(&shell.repository(), "/status"), Some(json!("no-solution")));
    assert_eq!(field(&shell.repository(), "/isReading"), Some(json!(false)));
    assert_eq!(field(&shell.repository(), "/branch"), Some(Value::Null));
    assert_eq!(field(&shell.changed_files(0, 10), "/fileCount"), Some(json!(0)));
    assert!(shell.next_read().is_none(), "there is nothing to read any more");
}

/// Covers GITBASE-015: the result of the solution that was open before must not show for the new one, and neither must its state while the new one is read.
#[test]
fn open_when_another_solution_was_read_should_show_only_the_new_one() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let (old, late, new) = (snapshot_fixture.create(), snapshot_fixture.create(), snapshot_fixture.create());
    let mut shell = GitShell::with_snapshot(&old).expect("the repository is read");
    shell.refresh();
    let late_read = shell.next_read().expect("a read was started");

    // Act
    shell.open_solution(&new.top_folder);

    // Assert
    let read = shell.next_read().expect("the new solution is read at once");
    let _is_wanted = late_read.answer(RepositoryReading::Ready(Box::new(late)));
    shell.context.run_until_parked();
    assert_eq!(read.folder(), new.top_folder);
    assert_eq!(field(&shell.repository(), "/status"), Some(json!("reading")));
    assert_eq!(field(&shell.repository(), "/branch"), Some(Value::Null));
    assert!(read.answer(RepositoryReading::Ready(Box::new(new.clone()))));
    shell.context.run_until_parked();
    assert_eq!(field(&shell.repository(), "/branch"), Some(json!(new.branch)));
}

/// A read that breaks off, for example because it could not be started, must not leave the service waiting for ever.
#[test]
fn refresh_when_the_read_before_ended_without_a_result_should_read_again() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create();
    let mut shell = GitShell::new().expect("the service can be created");
    shell.open_solution(&snapshot.top_folder);
    drop(shell.next_read().expect("a read was started"));
    shell.context.run_until_parked();
    let after_the_break = shell.repository();

    // Act
    shell.refresh();

    // Assert
    assert_eq!(field(&after_the_break, "/isReading"), Some(json!(false)));
    assert_eq!(field(&after_the_break, "/status"), Some(json!("unreadable")), "not knowing is not shown as anything else");
    shell.answer_next(RepositoryReading::Ready(Box::new(snapshot))).expect("the read is wanted");
    assert_eq!(field(&shell.repository(), "/status"), Some(json!("ready")));
}

/// Covers GITBASE-095: when Rustide exits, nobody waits for a read.
#[test]
fn drop_when_a_read_runs_should_end_it() {
    // Arrange
    let mut shell = GitShell::new().expect("the service can be created");
    shell.open_solution(Path::new("/work/Shop"));
    let read = shell.next_read().expect("a read was started");

    // Act
    drop(shell.service.take());

    // Assert
    // The application lets go of what nobody holds at the end of its next turn.
    shell.context.update(|_| ());
    shell.context.run_until_parked();
    assert!(read.is_unwanted());
}

/// Covers GITBASE-095 for the way Rustide really exits, where the service may outlive the event loop.
#[test]
fn quit_when_a_read_runs_should_end_it() {
    // Arrange
    let mut shell = GitShell::new().expect("the service can be created");
    shell.open_solution(Path::new("/work/Shop"));
    let read = shell.next_read().expect("a read was started");

    // Act
    shell.context.quit();

    // Assert
    shell.context.run_until_parked();
    assert!(read.is_unwanted());
}

/// Covers GITBASE-001 to GITBASE-004 with the installed Git, from the solution file to the states.
#[test]
fn open_when_git_is_installed_should_show_the_repository_above_the_solution() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write("src/Program.cs", "text").expect("the folder is writable");
    let watch = FolderWatch::start().expect("folders can be watched");
    let mut shell = GitShell::with_reader_and_watch(Arc::new(repository.program()), watch).expect("the service can be created");

    // Act
    shell.open_solution(&repository.path("src"));
    shell.finish_reading();

    // Assert
    let state = shell.repository();
    assert_eq!(field(&state, "/status"), Some(json!("ready")), "state: {state}");
    assert_eq!(field(&state, "/name"), Some(json!("Shop")));
    assert_eq!(field(&state, "/branch"), Some(json!("main")));
    assert_eq!(field(&shell.changed_files(0, 10), "/files/0/path"), Some(json!("src/Program.cs")));
}
