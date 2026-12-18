//! The [`JobObject`] type.

use std::{
    io,
    os::windows::{
        io::{AsHandle as _, AsRawHandle as _, BorrowedHandle, FromRawHandle as _, OwnedHandle},
        process::ChildExt as _,
    },
    process::{Child, Command},
    ptr,
};

use windows_sys::Win32::{
    Foundation::WAIT_OBJECT_0,
    System::{
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_LIMIT_INFORMATION,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
        },
        Threading::{CREATE_SUSPENDED, INFINITE, ResumeThread, WaitForSingleObject},
    },
};

use crate::background_process::{hide_console_window, hide_console_window_with_flags};

/// The exit code of programs that were ended. Like every code other than 0 it means that they did not succeed.
const ENDED_EXIT_CODE: u32 = 1;

/// The job object of a program. On Windows, what the program starts belongs to it too.
#[derive(Debug)]
pub(crate) struct JobObject {
    /// The job.
    job: OwnedHandle,
    /// The program, to wait for it.
    program: OwnedHandle,
}

impl JobObject {
    /// Starts `command` as the first program of a new job.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the program cannot be started.
    pub(crate) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        let job = create_job()?;
        // The program does not run before it is in the job, so that nothing it starts can be outside.
        hide_console_window_with_flags(command, CREATE_SUSPENDED);
        let spawned = command.spawn();
        // The caller may start the command again in another way.
        hide_console_window(command);
        let mut program = spawned?;
        match adopt(job.as_handle(), &program) {
            Ok(program_handle) => Ok((program, Self { job, program: program_handle })),
            Err(error) => {
                program.kill()?;
                Err(error)
            }
        }
    }

    /// Waits until the program has ended, and leaves it to the caller to ask how.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it cannot wait.
    #[expect(unsafe_code, reason = "waiting for a program while another thread may end it is a call into kernel32, which Rust can only make as unsafe code")]
    pub(crate) fn wait_for_program(&self) -> io::Result<()> {
        // SAFETY: `self` owns the handle, so it stays open during the call, which touches no memory of ours.
        let result = unsafe { WaitForSingleObject(self.program.as_raw_handle(), INFINITE) };
        if result == WAIT_OBJECT_0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    /// Ends every program of the job.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the programs cannot be ended.
    #[expect(unsafe_code, reason = "ending the programs of a job is a call into kernel32, which Rust can only make as unsafe code")]
    pub(crate) fn end(&self) -> io::Result<()> {
        // SAFETY: `self` owns the handle, so it stays open during the call. Rustide itself is never in the job, so no code of ours is cut off.
        let result = unsafe { TerminateJobObject(self.job.as_raw_handle(), ENDED_EXIT_CODE) };
        check(result)
    }
}

/// Puts the suspended `program` into `job`, lets it run, and returns a handle to it. From then on it runs on when the last handle to the job is closed.
fn adopt(job: BorrowedHandle<'_>, program: &Child) -> io::Result<OwnedHandle> {
    assign(job, program.as_handle())?;
    let program_handle = program.as_handle().try_clone_to_owned()?;
    resume(program.main_thread_handle())?;
    // Not before the program runs: if Rustide crashed in between, nobody would ever let it run.
    set_limits(job, 0)?;
    Ok(program_handle)
}

/// Creates a job whose programs Windows ends when the last handle to it is closed, also when that happens because Rustide crashed.
fn create_job() -> io::Result<OwnedHandle> {
    let job = create_job_without_limits()?;
    set_limits(job.as_handle(), JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE)?;
    Ok(job)
}

/// Creates a job without limits, whose programs run on when the last handle to it is closed.
#[expect(unsafe_code, reason = "creating a job is a call into kernel32, which Rust can only make as unsafe code")]
fn create_job_without_limits() -> io::Result<OwnedHandle> {
    // SAFETY: Both pointers may be null: the job then has the usual access rights, no other program inherits the handle, and it has no name.
    let job = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
    if job.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: The handle was just created, is not null, belongs to nobody else, and is closed with CloseHandle, as `OwnedHandle` does.
    Ok(unsafe { OwnedHandle::from_raw_handle(job) })
}

/// Replaces the limits of `job` by those that `flags` names. They must be limits that need no value.
#[expect(unsafe_code, reason = "setting the limits of a job is a call into kernel32, which Rust can only make as unsafe code")]
fn set_limits(job: BorrowedHandle<'_>, flags: JOB_OBJECT_LIMIT) -> io::Result<()> {
    let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
        BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION { LimitFlags: flags, ..Default::default() },
        ..Default::default()
    };
    let size = u32::try_from(size_of_val(&limits)).map_err(io::Error::other)?;
    // SAFETY: The handle is borrowed, so it stays open during the call. The pointer is to `limits`, which lives until the call returns, is of the type that
    // `JobObjectExtendedLimitInformation` stands for, and is `size` bytes long. Windows only reads it.
    let result = unsafe { SetInformationJobObject(job.as_raw_handle(), JobObjectExtendedLimitInformation, ptr::from_ref(&limits).cast(), size) };
    check(result)
}

/// Puts `program` into `job`.
#[expect(unsafe_code, reason = "putting a program into a job is a call into kernel32, which Rust can only make as unsafe code")]
fn assign(job: BorrowedHandle<'_>, program: BorrowedHandle<'_>) -> io::Result<()> {
    // SAFETY: Both handles are borrowed, so they stay open during the call, which touches no memory of ours.
    let result = unsafe { AssignProcessToJobObject(job.as_raw_handle(), program.as_raw_handle()) };
    check(result)
}

/// Lets the suspended `thread` of another program run.
#[expect(unsafe_code, reason = "letting a suspended thread run is a call into kernel32, which Rust can only make as unsafe code")]
fn resume(thread: BorrowedHandle<'_>) -> io::Result<()> {
    // SAFETY: The handle is borrowed, so it stays open during the call, and the thread belongs to another program, so it runs no code of ours.
    let previous_count = unsafe { ResumeThread(thread.as_raw_handle()) };
    if previous_count == u32::MAX { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// Turns the `result` of a Windows function, which is 0 when the function failed, into a [`Result`].
fn check(result: i32) -> io::Result<()> {
    if result == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

#[cfg(test)]
#[path = "../../tests/unit/process_tree/job_object.rs"]
mod tests;
