//! Ending a program that Rustide has not started.

use std::io;

#[cfg(windows)]
mod windows;

/// Ends the process with the number `process_id`, without waiting until it is gone. Right before that `is_replaced` is asked whether the number belongs to
/// another program than the one that is meant, which is left alone then.
///
/// On Windows the process ends at once. On Linux and macOS it gets the signal SIGTERM, which it can answer by cleaning up first or ignore.
///
/// # Errors
///
/// Returns an error of the kind [`NotFound`](io::ErrorKind::NotFound) when there is no such process any more or `is_replaced` holds, and the operating
/// system's error when the process may not be ended.
pub fn end_process(process_id: u32, is_replaced: &dyn Fn() -> bool) -> io::Result<()> {
    #[cfg(windows)]
    {
        windows::end_process(process_id, is_replaced)
    }
    #[cfg(unix)]
    {
        use rustix::process::{Pid, Signal, kill_process};
        let process = i32::try_from(process_id).ok().and_then(Pid::from_raw).ok_or(io::ErrorKind::NotFound)?;
        if is_replaced() {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(kill_process(process, Signal::TERM)?)
    }
}
