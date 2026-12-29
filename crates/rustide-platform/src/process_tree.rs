//! The [`ProcessTree`] type.

use std::{
    io,
    process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus},
    sync::Arc,
};

use parking_lot::Mutex;

#[cfg(windows)]
use crate::process_tree::job_object::JobObject as ProgramGroup;
#[cfg(unix)]
use crate::process_tree::process_group::ProcessGroup as ProgramGroup;
use crate::process_tree::started_programs::{ProgramOwner, StartedMark, has_started};

#[cfg(windows)]
mod job_object;
#[cfg(unix)]
mod process_group;
mod started_programs;

/// A program that Rustide runs in the background, together with everything it starts in turn, such as Git with the hooks it runs.
///
/// Dropping the tree ends nothing: the programs run on until they are done.
#[derive(Debug)]
pub struct ProcessTree {
    /// What lists the programs among those that Rustide has started. It goes first, before the operating system can give the number to the program of another
    /// tree.
    mark: StartedMark,
    /// The program itself. While the lock is held, its process identifier cannot be given to another program.
    program: Mutex<Child>,
    /// The program and everything it started, as the operating system keeps them together.
    group: Arc<ProgramGroup>,
}

impl ProcessTree {
    /// Starts `command` as a tree of its own, without a console window, and returns it with the streams that `command` asks to have piped.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the program cannot be started.
    pub fn spawn(command: &mut Command) -> io::Result<(Self, ProcessStreams)> {
        Self::spawn_owned(command, ProgramOwner::Rustide)
    }

    /// Starts `command` as [`Self::spawn`] does. It is a program that runs those of the user, such as a debugger, so only the program itself counts as started
    /// by Rustide in [`Self::has_started`].
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the program cannot be started.
    pub fn spawn_for_user(command: &mut Command) -> io::Result<(Self, ProcessStreams)> {
        Self::spawn_owned(command, ProgramOwner::User)
    }

    /// Starts `command`, whose own programs belong to `owner`.
    fn spawn_owned(command: &mut Command, owner: ProgramOwner) -> io::Result<(Self, ProcessStreams)> {
        let (mut program, group) = ProgramGroup::spawn(command)?;
        let streams = ProcessStreams { stdin: program.stdin.take(), stdout: program.stdout.take(), stderr: program.stderr.take() };
        let group = Arc::new(group);
        let mark = StartedMark::new(program.id(), Arc::clone(&group), owner);
        Ok((Self { mark, program: Mutex::new(program), group }, streams))
    }

    /// Returns the number of the program's process.
    pub const fn id(&self) -> u32 {
        self.mark.id()
    }

    /// Returns whether the process `process_id` was started by this process as a tree, or by a program of one in turn, also when that and the tree are gone.
    ///
    /// This asks the operating system what belongs together, so it belongs on a background thread. On Linux and macOS a program that has begun a process group
    /// of its own is not known any more once the program that started it has ended.
    pub fn has_started(process_id: u32) -> bool {
        has_started(process_id)
    }

    /// Waits until the program has ended and returns how. What it started may still be running then. This can be called more than once, and while another
    /// thread calls [`Self::end`].
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it cannot tell how the program ended.
    pub fn wait(&self) -> io::Result<ExitStatus> {
        let known_status = self.program.lock().try_wait()?;
        if let Some(status) = known_status {
            return Ok(status);
        }
        // The lock is not held meanwhile, so that the tree can be ended.
        self.group.wait_for_program()?;
        self.program.lock().wait()
    }

    /// Ends the program and everything it started, without waiting until they are gone. Nothing happens when the program has already ended: what it left behind
    /// runs on.
    ///
    /// On Windows all of them end at once, except for what the program started in its very first moment, before it could be put into the tree. On Linux and
    /// macOS they get the signal SIGTERM, so that a program such as Git can remove its lock files first; one that ignores the signal, or that has left the tree
    /// by starting a process group of its own, runs on.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the programs cannot be ended.
    pub fn end(&self) -> io::Result<()> {
        let mut program = self.program.lock();
        if program.try_wait()?.is_some() {
            return Ok(());
        }
        // The program may have ended by itself just now, which some systems answer with an error.
        self.group.end().or_else(|error| if program.try_wait()?.is_some() { Ok(()) } else { Err(error) })
    }

    /// Ends the program and everything it started by force, also what a program that has already ended left behind, without waiting until they are gone. None
    /// of them gets the time to clean up, so this is for work that can be done again, such as a build; [`Self::end`] is for everything else.
    ///
    /// On Linux and macOS nothing happens once [`Self::wait`] has told how the program ended, because the number that stands for the tree may belong to other
    /// programs from then on. Call this first, then.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the programs cannot be ended.
    pub fn end_by_force(&self) -> io::Result<()> {
        let mut program = self.program.lock();
        let others_ended = self.group.end_by_force();
        // A program can leave its group on Linux and macOS, so it is ended by itself as well. One that has ended already is no error.
        program.kill().and(others_ended)
    }

    /// Ends the program itself by force, without waiting until it is gone, and leaves everything that it started running: for a program that has let go of what
    /// it started, such as a debugger after it has detached. One that has ended already is no error.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the program cannot be ended.
    pub fn end_alone_by_force(&self) -> io::Result<()> {
        self.program.lock().kill()
    }
}

/// Rustide's ends of a program's standard streams. Each is there when the command asked to have it piped.
#[derive(Debug)]
pub struct ProcessStreams {
    /// Writes to the program's input.
    pub stdin: Option<ChildStdin>,
    /// Reads the program's output.
    pub stdout: Option<ChildStdout>,
    /// Reads the program's error output.
    pub stderr: Option<ChildStderr>,
}
