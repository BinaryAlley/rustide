//! The [`ProgramStart`] type: what is started for a project, and starting it as a process of its own (STARTBAR-023).

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
};

use rustide_platform::{can_show_console_window, show_console_window};

use crate::started_program::StartedProgram;

/// What the console host is run with before the program and its arguments: `rustide-cli console --window -- <program> <arguments>` (STARTBAR-023).
const CONSOLE_HOST_ARGUMENTS: [&str; 3] = ["console", "--window", "--"];

/// What is started for a project, as its start target says (STARTBAR-015).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramStart {
    /// The program itself, or the .NET host that runs it.
    pub command: String,
    /// The arguments in order, each a single argument.
    pub arguments: Vec<String>,
    /// The folder that the program starts in.
    pub working_directory: PathBuf,
    /// The environment variables that the program gets besides those of Rustide, or in place of them (DEBUGRUN-182).
    pub environment: BTreeMap<String, String>,
    /// Whether the program wants a console window, and is not one with windows of its own.
    pub is_console_program: bool,
}

/// Starts a program and returns it, or why it could not be started. It is called on a thread of its own, never on the UI thread.
pub(crate) type ProgramStarter = Arc<dyn Fn(&ProgramStart) -> Result<StartedProgram, String> + Send + Sync>;

/// Returns the command that starts `start` (STARTBAR-023).
///
/// A console program runs in a console window of its own, under the console host at `console_host`, which keeps the window open when the program has
/// ended. A program with windows of its own gets no console. Neither gets the standard streams of Rustide, which may be those of an agent: the console
/// host opens the console of its window itself.
///
/// # Errors
///
/// Returns why a console program cannot be started: `can_show_console` says that this system opens no console window, or there is no console host.
pub(crate) fn start_command(start: &ProgramStart, console_host: Option<&Path>, can_show_console: bool) -> Result<Command, String> {
    let mut command = if start.is_console_program {
        if !can_show_console {
            return Err("Console programs can be started on Windows only so far: Rustide opens no console window on this system yet.".to_owned());
        }
        let Some(host) = console_host else {
            return Err("Rustide's console host, rustide-cli, was not found beside Rustide, so the program gets no console window.".to_owned());
        };
        let mut command = Command::new(host);
        command.args(CONSOLE_HOST_ARGUMENTS).arg(&start.command);
        show_console_window(&mut command);
        command
    } else {
        Command::new(&start.command)
    };
    command.args(&start.arguments).current_dir(&start.working_directory).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // The console host hands its environment on to the program.
    command.envs(&start.environment);
    Ok(command)
}

/// Starts `start` as a process of its own, under the console host at `console_host` when the program wants a console (STARTBAR-023). This starts a
/// process and looks for a file, so it is called on a thread of its own.
///
/// # Errors
///
/// Returns why the program could not be started: the reason of [`start_command`], or the operating system's.
pub(crate) fn start_program(start: &ProgramStart, console_host: Option<&Path>) -> Result<StartedProgram, String> {
    let console_host = console_host.filter(|host| host.is_file());
    let mut command = start_command(start, console_host, can_show_console_window())?;
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    Ok(StartedProgram {
        process_id: child.id(),
        wait: Box::new(move || match child.wait() {
            Ok(status) => status.code(),
            Err(error) => {
                tracing::debug!(%error, "a started program could not be waited for");
                None
            }
        }),
    })
}

#[cfg(test)]
#[path = "../tests/unit/program_start.rs"]
mod tests;
