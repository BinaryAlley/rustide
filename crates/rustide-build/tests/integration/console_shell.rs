//! [`ConsoleShell`]: the debugging shell with a stand-in for what opens console windows, so that a debugged console program gets a window that is none.

use rustide_debug_adapter::fixtures::{FakeDebugAdapter, FakeDebuggedProgram};
use rustide_debug_console::fixtures::{FakeConsoleWindow, FakeConsoleWindows};
use serde_json::json;

use crate::{
    build_shell::BuildShell,
    debugging_shell::DebuggingShell,
    fake_starter::FakeStarter,
    startup_item::{SOLUTION, projects},
};

/// The state that tells what the console window of the debugged program shows (DEBUGRUN-149).
pub(crate) const CONSOLE_STATE: &str = "debug.console";

/// The program that a start of the solution starts, as its start target names it.
pub(crate) const PROGRAM: &str = "Zeta.exe";

/// The debugging shell and what stands in for its console windows.
pub(crate) struct ConsoleShell {
    /// The shell.
    pub(crate) debugging: DebuggingShell,
    /// The windows that were asked for.
    pub(crate) consoles: FakeConsoleWindows,
}

impl ConsoleShell {
    /// Sets up the shell with `fake_adapter` as its debugger and console programs to start.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new(fake_adapter: FakeDebugAdapter) -> Result<Self, String> {
        Self::with_programs(fake_adapter, true)
    }

    /// Sets up the shell as [`ConsoleShell::new`] does, with programs that have windows of their own.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_windowed_program(fake_adapter: FakeDebugAdapter) -> Result<Self, String> {
        Self::with_programs(fake_adapter, false)
    }

    /// Starts the program as a person does, and waits until it runs. Returns its window too, whose host has greeted.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    pub(crate) fn start_with_window(&self) -> Result<(FakeConsoleWindow, FakeDebuggedProgram), String> {
        let program = self.debugging.start_running()?;
        let window = self.consoles.next_window().ok_or("no console window was opened for the program")?;
        Ok((window, program))
    }

    /// Waits until the state says that the window is there, or with `false` that it is not, and returns whether it did in time.
    pub(crate) fn wait_for_open(&self, is_open: bool) -> bool {
        self.debugging.shell.wait_until_shown(|waiting| waiting.state(CONSOLE_STATE).get("isOpen") == Some(&json!(is_open)))
    }

    /// Sets up the shell with programs that are console programs or not.
    fn with_programs(fake_adapter: FakeDebugAdapter, are_console_programs: bool) -> Result<Self, String> {
        let (starter, consoles) = (FakeStarter::new(), FakeConsoleWindows::default());
        let (connect, open) = (fake_adapter.connector(), consoles.opener());
        let mut solution_projects = projects();
        for target in solution_projects.iter_mut().filter_map(|(_, target)| target.as_mut()) {
            target.is_console_program = are_console_programs;
        }
        let configure = |options| starter.configure(options).with_debugger_connection(connect).with_console_windows(open);
        let shell = BuildShell::with_programs(SOLUTION, &solution_projects, configure)?;
        Ok(Self { debugging: DebuggingShell { shell, starter, fake_adapter }, consoles })
    }
}
