//! The [`ContainerEngineClient`] type.

use std::{
    env,
    ffi::OsString,
    path::PathBuf,
    process::{Command, Stdio},
};

use rustide_platform::hide_console_window;

/// The names of the client programs that Rustide looks for, in this order (CONTAINERS-011).
const CLIENT_NAMES: [&str; 2] = ["docker", "podman"];

/// The environment variable that names the only client that Rustide tries (CONTAINERS-017).
const CLIENT_VARIABLE: &str = "RUSTIDE_CONTAINER_CLIENT";

/// The command-line client of a container engine on the user's computer (CONTAINERS-010). Each run looks for it again, so one that is installed while Rustide
/// runs is found.
///
/// It is started without a shell, with its arguments as a list, without a console window and without input, so that it can neither ask anything nor wait for
/// an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerEngineClient {
    /// The program's path, or its name, which is then looked for where the operating system looks for programs.
    path: PathBuf,
}

impl ContainerEngineClient {
    /// Creates the client at `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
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
        named.map_or_else(Self::installed, |program| vec![Self::new(program)])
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
