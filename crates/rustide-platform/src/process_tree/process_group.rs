//! The [`ProcessGroup`] type.

use std::{
    io, iter,
    os::unix::process::CommandExt as _,
    process::{Child, Command},
};

use rustix::{
    io::{Errno, retry_on_intr},
    process::{Pid, Signal, WaitId, WaitIdOptions, getpgid, kill_process_group, test_kill_process, test_kill_process_group, waitid},
};

use crate::runtime_programs::parent_of;

/// How many programs are looked at on the way from one to those that have started it. No real line is as long, and the numbers can change on the way.
const LONGEST_LINE: usize = 64;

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

    /// Returns the process `process_id`, the one that has started it, and so on, as far as they still run: a program can begin a group of its own.
    pub(crate) fn line_of(process_id: u32) -> impl Iterator<Item = u32> {
        iter::successors(Some(process_id), |id| parent_of(*id)).take(LONGEST_LINE)
    }

    /// Returns whether the process `process_id` is one of the group. One that nobody can ask about is none.
    pub(crate) fn includes(&self, process_id: u32) -> bool {
        let process = i32::try_from(process_id).ok().and_then(Pid::from_raw);
        process.is_some_and(|id| getpgid(Some(id)) == Ok(self.leader))
    }

    /// Returns whether any program of the group runs.
    pub(crate) fn has_programs(&self) -> bool {
        let is_identifier_ours = retry_on_intr(|| waitid(WaitId::Pid(self.leader), WaitIdOptions::EXITED | WaitIdOptions::NOWAIT | WaitIdOptions::NOHANG));
        // Nobody gets the number as long as anything is in the group. So a process that has it, although the first program is gone, has begun another group.
        let is_number_free = || test_kill_process(self.leader) == Err(Errno::SRCH);
        (is_identifier_ours.is_ok() || is_number_free()) && test_kill_process_group(self.leader).is_ok()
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

    /// Ends every program of the group by force. Nothing happens when somebody has asked already how the first one ended, because its process identifier can
    /// belong to another program after that.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the programs cannot be reached.
    pub(crate) fn end_by_force(&self) -> io::Result<()> {
        let is_identifier_ours = retry_on_intr(|| waitid(WaitId::Pid(self.leader), WaitIdOptions::EXITED | WaitIdOptions::NOWAIT | WaitIdOptions::NOHANG));
        match is_identifier_ours.and_then(|_| kill_process_group(self.leader, Signal::KILL)) {
            // Nobody is left in the group. macOS says that it may not reach those that have ended but whose parent has not asked yet how.
            Ok(()) | Err(Errno::CHILD | Errno::SRCH) => Ok(()),
            Err(Errno::PERM) if cfg!(target_os = "macos") => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
}
