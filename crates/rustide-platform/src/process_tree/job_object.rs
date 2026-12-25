//! The [`JobObject`] type.

use std::{
    io, iter,
    os::windows::io::{AsHandle as _, AsRawHandle as _, BorrowedHandle, FromRawHandle as _, OwnedHandle},
    process::{Child, Command},
    ptr,
};

use windows_sys::Win32::System::{
    JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JobObjectBasicAccountingInformation,
        QueryInformationJobObject, TerminateJobObject,
    },
    Threading::INFINITE,
};

use crate::{background_process::hide_console_window, handle_wait::wait_for_handle, process_handle::open_process};

/// The exit code of programs that were ended. Like every code other than 0 it means that they did not succeed.
const ENDED_EXIT_CODE: u32 = 1;

/// How many milliseconds a program that cannot be put into a job gets to end. One that is ending already needs only a moment.
const ENDING_TIME: u32 = 1_000;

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
    /// The program runs before it is in the job, so what it starts in its very first moment could be left outside. It is not started suspended instead, because
    /// then it would stay for ever, with the files and folders it keeps busy, when Rustide ends before it can let the program run.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the program cannot be started.
    pub(crate) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        let job = create_job()?;
        hide_console_window(command);
        let mut program = command.spawn()?;
        match Self::adopt(job, program.as_handle()) {
            Ok(adopted) => Ok((program, adopted)),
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
    pub(crate) fn wait_for_program(&self) -> io::Result<()> {
        wait_for_handle(self.program.as_handle(), INFINITE).map(drop)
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

    /// Ends every program of the job by force, which is the only way Windows has.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the programs cannot be ended.
    pub(crate) fn end_by_force(&self) -> io::Result<()> {
        self.end()
    }

    /// Returns the process `process_id` alone: a job keeps everything together that its programs start, so nobody has to look for whoever started one.
    pub(crate) fn line_of(process_id: u32) -> impl Iterator<Item = u32> {
        iter::once(process_id)
    }

    /// Returns whether the process `process_id` is one of the job. One that nobody can ask about is none.
    #[expect(unsafe_code, reason = "asking for the job of a program is a call into kernel32, which Rust can only make as unsafe code")]
    pub(crate) fn includes(&self, process_id: u32) -> bool {
        let Ok(process) = open_process(process_id) else { return false };
        let mut is_included = 0;
        // SAFETY: Both handles are owned here or by `self`, so they stay open during the call, and the result is valid and writable.
        let result = unsafe { IsProcessInJob(process.as_raw_handle(), self.job.as_raw_handle(), &raw mut is_included) };
        result != 0 && is_included != 0
    }

    /// Returns whether any program of the job runs, also when Windows does not tell.
    #[expect(unsafe_code, reason = "counting the programs of a job is a call into kernel32, which Rust can only make as unsafe code")]
    pub(crate) fn has_programs(&self) -> bool {
        let mut accounting = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        let Ok(size) = u32::try_from(size_of_val(&accounting)) else { return true };
        // SAFETY: `self` owns the handle, so it stays open during the call. The buffer is valid and writable for the struct that belongs to what is asked for,
        // and `size` is its size. The last pointer may be null.
        let result = unsafe {
            QueryInformationJobObject(self.job.as_raw_handle(), JobObjectBasicAccountingInformation, (&raw mut accounting).cast(), size, ptr::null_mut())
        };
        result == 0 || accounting.ActiveProcesses > 0
    }

    /// Puts the running `program` into `job`. A program that has ended meanwhile needs no job.
    fn adopt(job: OwnedHandle, program: BorrowedHandle<'_>) -> io::Result<Self> {
        let adopted = Self { job, program: program.try_clone_to_owned()? };
        match assign(adopted.job.as_handle(), program) {
            Err(error) if !wait_for_handle(program, ENDING_TIME)? => Err(error),
            _ => Ok(adopted),
        }
    }
}

/// Creates a job without limits, whose programs run on when the last handle to it is closed.
#[expect(unsafe_code, reason = "creating a job is a call into kernel32, which Rust can only make as unsafe code")]
fn create_job() -> io::Result<OwnedHandle> {
    // SAFETY: Both pointers may be null: the job then has the usual access rights, no other program inherits the handle, and it has no name.
    let job = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
    if job.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: The handle was just created, is not null, belongs to nobody else, and is closed with CloseHandle, as `OwnedHandle` does.
    Ok(unsafe { OwnedHandle::from_raw_handle(job) })
}

/// Puts `program` into `job`.
#[expect(unsafe_code, reason = "putting a program into a job is a call into kernel32, which Rust can only make as unsafe code")]
fn assign(job: BorrowedHandle<'_>, program: BorrowedHandle<'_>) -> io::Result<()> {
    // SAFETY: Both handles are borrowed, so they stay open during the call, which touches no memory of ours.
    let result = unsafe { AssignProcessToJobObject(job.as_raw_handle(), program.as_raw_handle()) };
    check(result)
}

/// Turns the `result` of a Windows function, which is 0 when the function failed, into a [`Result`].
fn check(result: i32) -> io::Result<()> {
    if result == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

#[cfg(test)]
#[path = "../../tests/unit/process_tree/job_object.rs"]
mod tests;
