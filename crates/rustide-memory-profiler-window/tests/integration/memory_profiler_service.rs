//! Integration tests for [`rustide_memory_profiler_window::MemoryProfilerService`]: the command that opens the document, and what it tells without a session.

use std::{fs, path::Path};

use rustide_commands::{CommandId, CommandOutcome};
use rustide_memory_profiler_window::register_memory_profiler;
use rustide_process_diagnostics::fixtures::FakeHeapStep;
use rustide_user_interface::{CommandDispatcher, ExitProgress, exit_progress, exit_rustide};
use rustide_workspace::fixtures::FakeMemoryProfiler;
use serde_json::{Value, json};

use crate::profiler_shell::{ProfilerShell, profiling};

/// Covers MEMPROF-002 and MEMPROF-004.
#[test]
fn run_when_there_is_no_session_should_open_one_document_that_says_so() {
    // Arrange
    let shell = ProfilerShell::new(FakeMemoryProfiler::new()).expect("the shell starts");
    let before = shell.state("/document");

    // Act
    let outcomes = [shell.run("debug.memory-profiler", &[]), shell.run("debug.memory-profiler", &[])];

    // Assert
    assert!(outcomes.iter().all(|outcome| matches!(outcome, CommandOutcome::Completed)), "{outcomes:?}");
    assert_eq!((before, shell.titles()), (Value::Null, vec!["Memory Profiler".to_owned()]));
    assert_eq!(shell.state("/session"), Value::Null);
    assert!(shell.state("/document").is_string() && shell.state("/message").is_string(), "{}", shell.state(""));
    assert_eq!(shell.state("/snapshots"), json!([]));
}

/// Covers MEMPROF-002: the document is closed like any other, and the command opens it again.
#[test]
fn run_when_the_document_was_closed_should_open_another() {
    // Arrange
    let shell = ProfilerShell::new(FakeMemoryProfiler::new()).expect("the shell starts");
    shell.run("debug.memory-profiler", &[]);
    let first = shell.state("/document");

    // Act
    let closed = shell.run("window.close-document", &[]);
    let without = (shell.titles().len(), shell.state("/document"));
    shell.run("debug.memory-profiler", &[]);

    // Assert
    assert!(matches!(closed, CommandOutcome::Completed), "{closed:?}");
    assert_eq!(without, (0, Value::Null));
    assert_eq!(shell.titles().len(), 1);
    assert_ne!(shell.state("/document"), first);
}

/// Covers MEMPROF-002: the command and the document have the glyph of the Memory Profiler, Take Snapshot has the camera, and both are drawings of ours.
#[test]
fn run_when_the_document_is_open_should_have_the_icons_of_the_memory_profiler() {
    // Arrange
    let shell = ProfilerShell::new(FakeMemoryProfiler::new()).expect("the shell starts");
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");
    let icon_of = |id| shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)).and_then(|command| command.icon));

    // Act
    shell.run("debug.memory-profiler", &[]);

    // Assert
    let documents = shell.context.read(|app| shell.documents.read(app).documents().iter().map(|entry| entry.icon_name(app)).collect::<Vec<_>>());
    assert_eq!(documents, ["memory-profiler"]);
    assert_eq!((icon_of("debug.memory-profiler"), icon_of("memory-profiler.take-snapshot")), (Some("memory-profiler"), Some("take-snapshot")));
    let missing: Vec<&str> = ["memory-profiler", "take-snapshot"].into_iter().filter(|icon| !sources.join(format!("{icon}.pcraft")).is_file()).collect();
    assert_eq!(missing, Vec::<&str>::new());
}

/// Covers MEMPROF-100 with EXITING-010: an exit is no crash, so Rustide ends only when the file of a snapshot that is being taken is gone (finding 3 of the
/// sweep of the Memory Profiler).
#[test]
fn exit_rustide_when_a_snapshot_is_being_taken_should_leave_no_file() {
    // Arrange
    let shell = profiling(&FakeHeapStep::unfinished_small_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    let folder_count = |of: &ProfilerShell| fs::read_dir(of.computer.temporary_folder()).map(Iterator::count).ok();
    shell.wait_until(|waiting| folder_count(waiting) == Some(1));

    // Act
    shell.context.update(exit_rustide);

    // Assert
    shell.wait_until(|waiting| waiting.context.read(exit_progress) == ExitProgress::Ended);
    assert_eq!(folder_count(&shell), Some(0));
}

/// The registration says so when something is registered already, as with any feature.
#[test]
fn register_memory_profiler_when_called_twice_should_return_an_error() {
    // Arrange
    let shell = ProfilerShell::new(FakeMemoryProfiler::new()).expect("the shell starts");
    let profiler = shell.computer.start();

    // Act
    let second = shell.context.update(|app| register_memory_profiler(app, &shell.solution, &shell.documents, move || profiler).map(drop));

    // Assert
    assert!(second.is_err());
}
