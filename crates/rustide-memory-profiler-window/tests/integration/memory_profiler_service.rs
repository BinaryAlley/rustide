//! Integration tests for [`rustide_memory_profiler_window::MemoryProfilerService`]: the command that opens the document, and what it tells without a session.

use rustide_commands::CommandOutcome;
use rustide_memory_profiler_window::register_memory_profiler;
use rustide_workspace::fixtures::FakeMemoryProfiler;
use serde_json::{Value, json};

use crate::profiler_shell::ProfilerShell;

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
