//! The [`ProfiledSession`] type.

use gpui::Task;
use rustide_process_diagnostics::ProcessDiagnostics;
use rustide_workspace::{MemorySession, MemorySessionError};
use serde_json::{Value, json};

use crate::{memory_graph::MemoryGraph, shown_allocations::ShownAllocations, snapshot_condition::ActiveCondition};

/// How the program of a session came to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionOrigin {
    /// Rustide attached to the running program (MEMPROF-011).
    Attached,
    /// Rustide debugs it (MEMPROF-010).
    Debugged,
    /// There is no program, because the snapshot was opened from a file (MEMPROF-102).
    File,
}

/// Whether the program can still be asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionConnection {
    /// It runs, or is paused.
    Attached,
    /// The user has detached Rustide from it.
    Detached,
    /// It has ended.
    Ended,
}

/// What measures the memory of the program of a session as long as it is kept (MEMPROF-023).
#[derive(Debug)]
pub(crate) struct SessionMeasuring {
    /// What asks the program.
    pub(crate) _collection: ProcessDiagnostics,
    /// The task that takes what it finds out.
    pub(crate) _task: Task<()>,
}

/// The memory session of a document with what keeps it up to date.
#[derive(Debug)]
pub(crate) struct ProfiledSession {
    /// The session.
    pub(crate) memory: MemorySession,
    /// How the program came to it.
    pub(crate) origin: SessionOrigin,
    /// The task that takes the news of the session.
    pub(crate) _news: Task<()>,
    /// The task that looks whether the program has ended, when no debugger tells it (MEMPROF-028).
    pub(crate) watching: Option<Task<()>>,
    /// The graph of its memory, unless the session has no program (MEMPROF-021).
    pub(crate) graph: Option<MemoryGraph>,
    /// What measures the memory while the program can be asked.
    pub(crate) measuring: Option<SessionMeasuring>,
    /// The condition on which snapshots are taken by themselves (MEMPROF-026).
    pub(crate) condition: Option<ActiveCondition>,
    /// What is asked about its allocations (MEMPROF-090).
    pub(crate) allocations: Option<ShownAllocations>,
}

impl ProfiledSession {
    /// Returns whether the program can still be asked.
    pub(crate) fn connection(&self) -> SessionConnection {
        match self.memory.check_can_take() {
            Err(MemorySessionError::ProgramEnded | MemorySessionError::FromFile) => SessionConnection::Ended,
            Err(MemorySessionError::Detached) => SessionConnection::Detached,
            _ => SessionConnection::Attached,
        }
    }

    /// Ends measuring the memory, and with it the condition. What was measured stays.
    pub(crate) fn stop_measuring(&mut self) {
        (self.measuring, self.condition) = (None, None);
        if let Some(graph) = &mut self.graph {
            graph.stop();
        }
    }

    /// Returns whether Detach shows: only for a program that Rustide attached to, and only once (MEMPROF-020).
    pub(crate) fn can_detach(&self) -> bool {
        self.origin == SessionOrigin::Attached && self.connection() == SessionConnection::Attached
    }

    /// Returns why no snapshot can be taken now, if that is so (MEMPROF-037, MEMPROF-039).
    pub(crate) fn take_refusal(&self) -> Option<String> {
        self.memory.check_can_take().err().map(|error| sentence(&error))
    }

    /// Returns the bar of the session as state (MEMPROF-020).
    pub(crate) fn state(&self) -> Value {
        let program = self.memory.program();
        let origin = match self.origin {
            SessionOrigin::Attached => "attached",
            SessionOrigin::Debugged => "debugged",
            SessionOrigin::File => "file",
        };
        let connection = match self.connection() {
            SessionConnection::Attached => "attached",
            SessionConnection::Detached => "detached",
            SessionConnection::Ended => "ended",
        };
        json!({ "name": program.name, "process": program.process_id, "origin": origin, "connection": connection, "canDetach": self.can_detach() })
    }
}

/// Returns `error` as a sentence of its own.
pub(crate) fn sentence(error: &impl ToString) -> String {
    let text = error.to_string();
    let mut letters = text.chars();
    let first: String = letters.next().into_iter().flat_map(char::to_uppercase).collect();
    format!("{first}{}.", letters.as_str())
}
