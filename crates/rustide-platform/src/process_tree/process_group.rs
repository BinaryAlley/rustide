//! The [`ProcessGroup`] type.

use std::{
    io,
    os::unix::process::CommandExt as _,
    process::{Child, Command},
};

use rustix::{
    io::{Errno, retry_on_intr},
    process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid},
};

/// The process group of a program. On Linux and macOS, what the program starts belongs to it too.
#[derive(Debug)]
pub(crate) struct ProcessGroup {
    /// The process identifier of the program, which is also that of the group.
    leader: Pid,
}

impl ProcessGroup {
    /// Starts `command` as the first program of a new group.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the program cannot be started.
    pub(crate) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        let program = command.process_group(0).spawn()?;
        let leader = Pid::from_child(&program);
        Ok((program, Self { leader }))
    }

    /// Waits until the program has ended, and leaves it to the caller to ask how. Its process identifier stays taken until the caller does.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it cannot wait.
    pub(crate) fn wait_for_program(&self) -> io::Result<()> {
        match retry_on_intr(|| waitid(WaitId::Pid(self.leader), WaitIdOptions::EXITED | WaitIdOptions::NOWAIT)) {
            // Without a child, another thread that waited has already asked how the program ended.
            Ok(_) | Err(Errno::CHILD) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    /// Asks every program of the group to end. The caller makes sure that nobody has asked yet how the first one ended, because its process identifier can
    /// belong to another program after that.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the programs cannot be reached.
    pub(crate) fn end(&self) -> io::Result<()> {
        Ok(kill_process_group(self.leader, Signal::TERM)?)
    }
}
