//! The [`BuildOptions`] type.

use std::{fmt, path::PathBuf, sync::Arc, time::Duration};

use rustide_debug_adapter::{AdapterConnection, DebugAdapterError, DebugAdapterLaunchOptions};
use rustide_debug_console::ConsoleWindow;
use rustide_workspace::{HostConnection, HostLaunchOptions, WorkspaceError};

use crate::{
    program_start::{ProgramStart, ProgramStarter, start_program},
    started_program::StartedProgram,
};

/// How long a cancelled build gets to end by itself (BUILD-041).
const DEFAULT_CANCEL_LIMIT: Duration = Duration::from_secs(5);

/// Starts the process of one build and returns the connection to it. It is called on a thread of the build.
pub(crate) type BuildConnector = Arc<dyn Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync>;

/// Starts the debugger of one debugging session and returns the connection to it. It is called on a thread of the debugger's client.
pub(crate) type DebuggerConnector = Arc<dyn Fn() -> Result<AdapterConnection, DebugAdapterError> + Send + Sync>;

/// Opens a console window with the given title, or says why it cannot, as a part of a sentence. It is called on a thread of the debugger's client.
pub(crate) type ConsoleOpener = Arc<dyn Fn(&str) -> Result<ConsoleWindow, String> + Send + Sync>;

/// How builds are run, and how the programs that they build are started and debugged.
#[derive(Clone)]
pub struct BuildOptions {
    /// What starts the process of a build.
    pub(crate) connect: BuildConnector,
    /// How long a cancelled build gets to end by itself.
    pub(crate) cancel_limit: Duration,
    /// Where the configurations chosen last for each solution are kept, or `None` to keep them in memory only.
    pub(crate) configuration_folder: Option<PathBuf>,
    /// The console host under which console programs are started, or `None` when there is none (STARTBAR-023).
    console_host: Option<PathBuf>,
    /// What starts programs instead of the operating system, or `None` to start them really.
    program_starter: Option<ProgramStarter>,
    /// What starts the debugger of a debugging session.
    debugger: DebuggerConnector,
    /// What opens the console windows of debugged programs, or `None` when these get none.
    console_windows: Option<ConsoleOpener>,
}

impl BuildOptions {
    /// Creates options that build with the host that `host_options` start, in a process of its own for each build.
    pub fn new(host_options: HostLaunchOptions) -> Self {
        let build_options = host_options.for_builds();
        Self::with_connection(move || build_options.spawn())
    }

    /// Creates options that get the connection to the process of each build from `connect`, which is called on a background thread.
    pub fn with_connection(connect: impl Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync + 'static) -> Self {
        Self {
            connect: Arc::new(connect),
            cancel_limit: DEFAULT_CANCEL_LIMIT,
            configuration_folder: None,
            console_host: None,
            program_starter: None,
            debugger: spawning(DebugAdapterLaunchOptions::from_environment()),
            console_windows: None,
        }
    }

    /// Returns the options with `limit` as the time that a cancelled build gets to end by itself, before it is ended by force. It is five seconds otherwise.
    #[must_use]
    pub fn with_cancel_limit(mut self, limit: Duration) -> Self {
        self.cancel_limit = limit;
        self
    }

    /// Returns the options that keep the active configuration and platform of each solution in `folder`, or in memory only when it is `None` (BUILDCONFIG-022).
    #[must_use]
    pub fn with_configuration_folder(mut self, folder: Option<PathBuf>) -> Self {
        self.configuration_folder = folder;
        self
    }
}

impl BuildOptions {
    /// Returns the options that start console programs under the console host at `console_host`, which keeps their console window open when they have
    /// ended (STARTBAR-023). It is run as `<console_host> console --window -- <program> <arguments>`. With `None`, or while no such file exists, a console
    /// program is started by itself.
    #[must_use]
    pub fn with_console_host(mut self, console_host: Option<PathBuf>) -> Self {
        self.console_host = console_host;
        self
    }

    /// Returns the options that hand each program to `starter` instead of starting it, for tests that start nothing real. `starter` is called on a
    /// thread of its own.
    #[must_use]
    pub fn with_program_starter(mut self, starter: impl Fn(&ProgramStart) -> Result<StartedProgram, String> + Send + Sync + 'static) -> Self {
        self.program_starter = Some(Arc::new(starter));
        self
    }

    /// Returns what starts programs as these options say.
    pub(crate) fn program_starter(&self) -> ProgramStarter {
        let console_host = self.console_host.clone();
        self.program_starter.clone().unwrap_or_else(|| Arc::new(move |start| start_program(start, console_host.as_deref())))
    }
}

impl BuildOptions {
    /// Returns the options that start the debugger of each debugging session as `debugger_options` say. Otherwise it is the debugger that stands beside
    /// Rustide, or the one that the environment names ([`DebugAdapterLaunchOptions::from_environment`]).
    #[must_use]
    pub fn with_debugger(mut self, debugger_options: DebugAdapterLaunchOptions) -> Self {
        self.debugger = spawning(debugger_options);
        self
    }

    /// Returns the options that get the connection to the debugger of each debugging session from `connect`, which is called on a background thread: for
    /// tests that start no real debugger.
    #[must_use]
    pub fn with_debugger_connection(mut self, connect: impl Fn() -> Result<AdapterConnection, DebugAdapterError> + Send + Sync + 'static) -> Self {
        self.debugger = Arc::new(connect);
        self
    }

    /// Returns the options that open the console window of a debugged console program with `open`, which gets the title, returns when the window is there or
    /// cannot be opened, and is called on a background thread (DEBUGRUN-140). Without it, and without [`use_console_windows`](crate::use_console_windows), such a
    /// program runs as DEBUGRUN-006 says, and nothing is said about a window. Tests hand in a stand-in here.
    #[must_use]
    pub fn with_console_windows(mut self, open: impl Fn(&str) -> Result<ConsoleWindow, String> + Send + Sync + 'static) -> Self {
        self.console_windows = Some(Arc::new(open));
        self
    }

    /// Returns what opens the console windows of debugged programs as these options say.
    pub(crate) fn console_opener(&self) -> Option<ConsoleOpener> {
        self.console_windows.clone()
    }

    /// Returns what starts the debugger of a debugging session as these options say.
    pub(crate) fn debugger_connector(&self) -> DebuggerConnector {
        Arc::clone(&self.debugger)
    }
}

/// Returns what starts the debugger that `debugger_options` name.
fn spawning(debugger_options: DebugAdapterLaunchOptions) -> DebuggerConnector {
    Arc::new(move || debugger_options.spawn())
}

impl fmt::Debug for BuildOptions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("BuildOptions").field("cancel_limit", &self.cancel_limit).finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "../tests/unit/build_options.rs"]
mod tests;
