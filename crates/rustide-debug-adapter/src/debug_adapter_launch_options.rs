//! The [`DebugAdapterLaunchOptions`] type.

use std::{
    env::{self, consts::EXE_SUFFIX},
    ffi::OsString,
    fmt::Display,
    io::{BufRead, BufReader},
    path::{self, Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

use rustide_platform::ProcessTree;

use crate::{AdapterConnection, DebugAdapterError, adapter_connection::end_adapter};

/// The environment variable that names the debugger's program, for runs from the source tree.
const ADAPTER_PATH_VARIABLE: &str = "RUSTIDE_DEBUG_ADAPTER_PATH";

/// The folder beside the running program that holds the debugger, and the debugger's name in it.
const ADAPTER_NAME: &str = "netcoredbg";

/// The argument that makes netcoredbg speak the Debug Adapter Protocol on its standard streams.
const PROTOCOL_ARGUMENT: &str = "--interpreter=vscode";

/// How to start the debugger: netcoredbg, speaking the Debug Adapter Protocol on its standard streams.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugAdapterLaunchOptions {
    /// The debugger's program.
    adapter_path: PathBuf,
}

impl DebugAdapterLaunchOptions {
    /// Creates options that run the debugger at `adapter_path`.
    pub const fn new(adapter_path: PathBuf) -> Self {
        Self { adapter_path }
    }

    /// Returns the options for this process: the debugger from `RUSTIDE_DEBUG_ADAPTER_PATH`, or else `netcoredbg/netcoredbg` next to the running program.
    /// When the system does not say where that is, [`Self::spawn`] fails.
    pub fn from_environment() -> Self {
        let variable = env::var_os(ADAPTER_PATH_VARIABLE).map(|named| if is_relative_place(Path::new(&named)) { from_every_folder(named) } else { named });
        Self::new(adapter_path_from(variable, env::current_exe().ok()))
    }

    /// Returns the debugger's program.
    pub fn adapter_path(&self) -> &Path {
        &self.adapter_path
    }

    /// Starts the debugger as a tree of processes, forwarding its standard error to the log, and returns the connection to it.
    ///
    /// # Errors
    ///
    /// Returns [`DebugAdapterError::StartFailed`] when the debugger cannot be started, also because nobody knows where it is.
    pub fn spawn(&self) -> Result<AdapterConnection, DebugAdapterError> {
        let start_failed = |reason: &dyn Display| DebugAdapterError::StartFailed { reason: format!("{}: {reason}", self.adapter_path.display()) };
        if is_relative_place(&self.adapter_path) {
            return Err(start_failed(&"the system does not say where Rustide's program is, beside which the debugger lies"));
        }
        let (process, streams) = ProcessTree::spawn_for_user(&mut self.command()).map_err(|error| start_failed(&error))?;
        let (Some(stdout), Some(stdin), Some(stderr)) = (streams.stdout, streams.stdin, streams.stderr) else {
            end_adapter(Some(&process));
            return Err(start_failed(&"its standard streams are not available"));
        };
        let logged = thread::Builder::new().name("debug adapter log".to_owned()).spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                tracing::debug!(target: "debug_adapter", "{line}");
            }
        });
        if let Err(error) = logged {
            tracing::warn!(%error, "cannot read the debugger's log");
        }
        Ok(AdapterConnection { reader: Box::new(BufReader::new(stdout)), writer: Box::new(stdin), process: Some(process) })
    }

    /// Returns the command that starts the debugger, with its standard streams piped, ready to spawn.
    pub(crate) fn command(&self) -> Command {
        let mut command = Command::new(&self.adapter_path);
        command.arg(PROTOCOL_ARGUMENT).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        command
    }
}

/// Returns the debugger's program: `variable`, the value of `RUSTIDE_DEBUG_ADAPTER_PATH`, or else `netcoredbg/netcoredbg` in the folder of `program`,
/// Rustide's own. When nobody knows that folder the path is a relative one, from which nothing may be started (NEWPROJ-115).
pub(crate) fn adapter_path_from(variable: Option<OsString>, program: Option<PathBuf>) -> PathBuf {
    variable.map_or_else(
        || {
            let program_folder = program.and_then(|program| program.parent().map(Path::to_path_buf)).unwrap_or_default();
            program_folder.join(ADAPTER_NAME).join(format!("{ADAPTER_NAME}{EXE_SUFFIX}"))
        },
        PathBuf::from,
    )
}

/// Returns whether `path` names a place that depends on the current folder. A name without a folder does not: it is looked for in the `PATH`.
fn is_relative_place(path: &Path) -> bool {
    path.is_relative() && path.components().count() > 1
}

/// Returns the place that `named` means in the folder in which Rustide was started.
fn from_every_folder(named: OsString) -> OsString {
    path::absolute(&named).map_or(named, PathBuf::into_os_string)
}

#[cfg(test)]
#[path = "../tests/unit/debug_adapter_launch_options.rs"]
mod tests;
