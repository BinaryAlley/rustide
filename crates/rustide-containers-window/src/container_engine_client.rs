//! The [`ContainerEngineClient`] type.

use std::{
    env,
    ffi::OsString,
    path::PathBuf,
    process::{Command, Stdio},
};

use rustide_platform::hide_console_window;
use rustide_workspace::find_program;

use crate::{
    clean_text::{LINE_LIMIT, clean_line},
    error::EngineError,
};

/// The names of the client programs that Rustide looks for, in this order (CONTAINERS-011).
const CLIENT_NAMES: [&str; 2] = ["docker", "podman"];

/// The environment variable that names the only client that Rustide tries (CONTAINERS-017).
const CLIENT_VARIABLE: &str = "RUSTIDE_CONTAINER_CLIENT";

/// The command-line client of a container engine on the user's computer (CONTAINERS-010). Each run looks for it again, so one that is installed while Rustide
/// runs is found.
///
/// It is started without a shell, with its arguments as a list, without a console window and without input, so that it can neither ask anything nor wait for
/// an answer. Two clients are equal when they are the same program, whoever named it.
#[derive(Debug, Clone)]
pub struct ContainerEngineClient {
    /// The program's path, or its name, which is then looked for in the absolute folders of the `PATH`.
    path: PathBuf,
    /// Whether the environment variable named the program, so that the window names it when it cannot be started (CONTAINERS-017).
    is_from_variable: bool,
}

impl PartialEq for ContainerEngineClient {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

impl Eq for ContainerEngineClient {}

impl ContainerEngineClient {
    /// Creates the client at `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into(), is_from_variable: false }
    }

    /// Returns the clients that a terminal would run, in the order in which Rustide tries them (CONTAINERS-011).
    pub fn installed() -> Vec<Self> {
        CLIENT_NAMES.into_iter().map(Self::new).collect()
    }

    /// Returns the clients that Rustide tries, as the environment of this process says when Rustide starts: the program that the variable
    /// `RUSTIDE_CONTAINER_CLIENT` names and no other when the variable is set, and [`Self::installed`] when it is not (CONTAINERS-017).
    pub fn from_environment() -> Vec<Self> {
        Self::from_variable(env::var_os(CLIENT_VARIABLE))
    }

    /// Returns the clients that Rustide tries when the variable that names the client holds `named`: that program alone, whether it is a path, a name or
    /// nothing at all, and the installed ones when the variable is not set.
    pub(crate) fn from_variable(named: Option<OsString>) -> Vec<Self> {
        named.map_or_else(Self::installed, |program| vec![Self { is_from_variable: true, ..Self::new(program) }])
    }

    /// Returns what to say when none of `clients` can be started: the program that the environment variable names, cleaned and without the
    /// folders of its path, when it named one, and otherwise the programs that Rustide looks for (CONTAINERS-016, CONTAINERS-017, CONTAINERS-113).
    pub(crate) fn missing(clients: &[Self]) -> EngineError {
        match clients.iter().find(|client| client.is_from_variable) {
            Some(client) => {
                let program = client.path.file_name().unwrap_or_default();
                EngineError::NoNamedClient { program: clean_line(&program.to_string_lossy(), LINE_LIMIT) }
            }
            None => EngineError::NoClient,
        }
    }

    /// Returns the client with the path at which it is started, or `None` when it is only a name that no absolute folder of the `PATH` has (NEWPROJ-115).
    pub(crate) fn found(&self) -> Option<Self> {
        find_program(&self.path).map(|path| Self { path, ..self.clone() })
    }

    /// Returns the command that runs the client with `arguments`, with no input and with both of its outputs piped.
    pub(crate) fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(&self.path);
        hide_console_window(&mut command);
        command.args(arguments).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        command
    }

    /// Returns whether the client is a script for the command interpreter of Windows that is named with its folder and is not there. Windows does not
    /// fail to start such a script: it starts the interpreter to run it, which then says that it found nothing. So this is asked before the client is
    /// started. Every other program that is not there fails when it is started, and one that has only a name is looked for then (CONTAINERS-018).
    pub(crate) fn is_missing(&self) -> bool {
        let is_script = self.path.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("cmd") || ending.eq_ignore_ascii_case("bat"));
        let names_a_folder = self.path.parent().is_some_and(|folder| !folder.as_os_str().is_empty());
        is_script && names_a_folder && !self.path.is_file()
    }
}

#[cfg(test)]
#[path = "../tests/unit/container_engine_client.rs"]
mod tests;
