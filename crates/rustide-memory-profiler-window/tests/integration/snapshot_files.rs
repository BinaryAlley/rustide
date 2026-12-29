//! Integration tests for snapshots in files: those of the user, and those that are kept (specs/debugger/memory-profiler.md).

use std::{fs, path::Path};

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_process_diagnostics::fixtures::FakeHeapStep;
use rustide_user_interface::{CommandDispatcher, Setting, SettingsRegistry, StatusMessage};
use rustide_workspace::SnapshotStorageLimits;
use tempfile::TempDir;

use crate::profiler_shell::{ProfilerShell, profiling, two_programs};

/// Lets the profiler of `shell` keep snapshots in `folder`, as the user can.
fn keep_in(shell: &ProfilerShell, folder: &Path) {
    let setting = Setting::<String> { name: "memory-profiler.storage-folder", default: String::new(), description: "" };
    shell.context.update(|app| SettingsRegistry::set(app, &setting, folder.to_string_lossy().into_owned()));
}

/// Returns a shell whose session has a finished snapshot.
fn with_snapshot() -> ProfilerShell {
    let shell = profiling(&FakeHeapStep::small_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell
}

/// Saves the first snapshot of `shell` to `path` and waits for the file.
fn save(shell: &ProfilerShell, path: &Path) {
    shell.run("memory-profiler.save-snapshot", &[("snapshot", &shell.snapshot_id(0)), ("path", &path.to_string_lossy())]);
    shell.wait_until(|_| path.exists());
}

/// Covers MEMPROF-102.
#[test]
fn open_file_when_a_snapshot_was_saved_should_show_it_without_a_program() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let path = folder.path().join("orders.rtsnapshot");
    let shell = with_snapshot();
    let bytes = shell.state("/snapshots/0/sizes/objectBytes");
    save(&shell, &path);

    // Act
    shell.run("memory-profiler.open-file", &[("path", &path.to_string_lossy())]);

    // Assert
    shell.wait_until(|shell| shell.state("/session/origin") == "file");
    shell.settle();
    assert_eq!((shell.state("/session/name"), shell.state("/snapshots/0/sizes/objectBytes")), ("Shop".into(), bytes));
    assert_eq!((shell.state("/view"), shell.titles().len()), ("overview".into(), 2));
    shell.run("memory-profiler.open-file", &[("path", &path.to_string_lossy())]);
    assert_eq!(shell.titles().len(), 2, "the open document comes to the front");
}

/// Covers MEMPROF-045.
#[test]
fn compare_when_a_snapshot_was_added_from_a_file_should_compare_it() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let path = folder.path().join("orders.rtsnapshot");
    let shell = with_snapshot();
    save(&shell, &path);
    shell.run("memory-profiler.add-file", &[("path", &path.to_string_lossy())]);
    shell.wait_until(|shell| shell.state("/snapshots").as_array().is_some_and(|snapshots| snapshots.len() == 2));
    for place in 0..2 {
        shell.run("memory-profiler.choose-snapshot", &[("snapshot", &shell.snapshot_id(place))]);
    }

    // Act
    shell.run("memory-profiler.compare", &[]);

    // Assert
    shell.settle();
    assert_eq!(shell.state("/comparison/state"), "finished");
}

/// Covers MEMPROF-124: the document says what is wrong with a file.
#[test]
fn open_file_when_the_file_is_no_snapshot_should_say_so() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let path = folder.path().join("other.rtsnapshot");
    fs::write(&path, "This is a text.").expect("the folder can be written");
    let shell = ProfilerShell::new(two_programs()).expect("the shell starts");

    // Act
    shell.run("memory-profiler.open-file", &[("path", &path.to_string_lossy())]);

    // Assert
    shell.wait_until(|shell| shell.state("/message").as_str().is_some_and(|text| text.contains("no file with a memory snapshot")));
}

/// Covers MEMPROF-100 and MEMPROF-101: a document without a session lists what was kept.
#[test]
fn open_kept_when_a_snapshot_was_kept_should_open_it_again() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let shell = ProfilerShell::new(two_programs()).expect("the shell starts");
    keep_in(&shell, folder.path());
    shell.open_with_programs(2);
    shell.run("memory-profiler.attach", &[("process", "30")]);
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.run("debug.memory-profiler", &[]);
    shell.wait_until(|shell| shell.state("/kept/0/program") == "Shop");
    let name = shell.state("/kept/0/kept").as_str().map(str::to_owned).expect("it has a name");

    // Act
    shell.run("memory-profiler.open-kept", &[("kept", &name)]);

    // Assert
    shell.wait_until(|shell| shell.state("/session/origin") == "file");
    assert_eq!(shell.state("/snapshots/0/name"), "Snapshot 1");
}

/// Covers MEMPROF-100: closing loses nothing when the snapshot is kept, so nobody is asked.
#[test]
fn close_document_when_its_snapshot_is_kept_should_not_ask() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let shell = ProfilerShell::new(two_programs()).expect("the shell starts");
    keep_in(&shell, folder.path());
    shell.open_with_programs(2);
    shell.run("memory-profiler.attach", &[("process", "30")]);
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();

    // Act
    let closed = shell.run("window.close-document", &[]);

    // Assert
    assert!(matches!(closed, CommandOutcome::Completed), "{closed:?}");
    assert_eq!(shell.titles(), Vec::<String>::new());
}

/// Covers MEMPROF-153 and MEMPROF-141: the status bar and the state say that a snapshot is only in memory because the drive is too full, and closing asks.
#[test]
fn take_snapshot_when_the_drive_is_too_full_should_say_that_it_is_not_kept() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let computer = two_programs();
    computer.set_free_space([SnapshotStorageLimits::MINIMUM_FREE_SPACE]);
    let shell = ProfilerShell::new(computer).expect("the shell starts");
    keep_in(&shell, folder.path());
    shell.open_with_programs(2);
    shell.run("memory-profiler.attach", &[("process", "30")]);

    // Act
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();

    // Assert
    let status = shell.context.read(|app| StatusMessage::text(app).to_string());
    assert!(status.contains("only in memory") && status.contains("5 GB"), "{status}");
    assert_eq!((shell.state("/snapshots/0/state"), shell.state("/snapshots/0/isInFile")), ("complete".into(), false.into()));
    assert!(shell.state("/snapshots/0/notKeptBecause").as_str().is_some_and(|reason| reason.contains("5 GB")));
    let closed = shell.run("window.close-document", &[]);
    assert!(matches!(closed, CommandOutcome::Asked { .. }), "{closed:?}");
}

/// Covers MEMPROF-146: an agent without the permission neither saves nor opens anything.
#[test]
fn save_snapshot_when_an_agent_may_not_read_programs_should_write_nothing() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let path = folder.path().join("orders.rtsnapshot");
    let shell = with_snapshot();
    let count = shell.titles().len();
    let arguments = CommandArguments::default().with("snapshot", shell.snapshot_id(0)).with("path", path.to_string_lossy());

    // Act
    for id in ["memory-profiler.save-snapshot", "memory-profiler.open-file", "memory-profiler.add-file"] {
        let run = |app: &mut gpui::App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
        shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), run));
        shell.context.run_until_parked();
    }

    // Assert
    assert!(!path.exists());
    assert_eq!((shell.titles().len(), shell.state("/snapshots").as_array().map(Vec::len)), (count, Some(1)));
}
