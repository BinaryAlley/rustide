//! The [`ContainerEngineClient`] type.

use std::{
    path::PathBuf,
    process::{Command, Stdio},
};

use rustide_platform::hide_console_window;

/// The names of the client programs that Rustide looks for, in this order (CONTAINERS-011).
const CLIENT_NAMES: [&str; 2] = ["docker", "podman"];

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

    /// Returns the command that runs the client with `arguments`, with no input and with both of its outputs piped.
    pub(crate) fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(&self.path);
        hide_console_window(&mut command);
        command.args(arguments).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        command
    }

    /// Returns whether there is no such program. One that has only a name is looked for when it is started. Windows does not fail to start a script that is not
    /// there, because it starts another program to run it.
    pub(crate) fn is_missing(&self) -> bool {
        self.path.is_absolute() && !self.path.is_file()
    }
}
