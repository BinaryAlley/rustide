//! The [`NamedPipe`] type.

use std::{
    fs::{File, OpenOptions},
    io,
    os::windows::{
        fs::OpenOptionsExt as _,
        io::{AsHandle as _, AsRawHandle as _, FromRawHandle as _, OwnedHandle},
    },
    path::Path,
    ptr,
    time::{Duration, Instant},
};

use windows_sys::Win32::{
    Foundation::{ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_OPERATION_ABORTED, ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED, HANDLE},
    Storage::FileSystem::{FILE_FLAG_OVERLAPPED, ReadFile, SECURITY_IDENTIFICATION, WriteFile},
    System::{
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
        Pipes::{ConnectNamedPipe, DisconnectNamedPipe, GetNamedPipeClientProcessId, GetNamedPipeServerProcessId},
        Threading::CreateEventW,
    },
};

use crate::handle_wait::wait_for_handle;

/// One side of a named pipe, opened so that reading and writing can be given up.
#[derive(Debug)]
pub(crate) struct NamedPipe {
    /// The pipe.
    pipe: File,
    /// Set when the operation that goes on has finished. The operating system resets it when it begins one.
    finished: OwnedHandle,
}

impl NamedPipe {
    /// Connects to the pipe at `path`. The program behind it may learn who the user is, but not act as them.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it cannot connect.
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let finished = create_event()?;
        let pipe = OpenOptions::new().read(true).write(true).custom_flags(FILE_FLAG_OVERLAPPED).security_qos_flags(SECURITY_IDENTIFICATION).open(path)?;
        Ok(Self { pipe, finished })
    }

    /// Returns the server's side of a pipe that was created as `pipe`, so that operations on it can overlap.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it gives no event.
    pub(crate) fn from_server_end(pipe: OwnedHandle) -> io::Result<Self> {
        Ok(Self { pipe: File::from(pipe), finished: create_event()? })
    }

    /// Returns the same side of the pipe a second time. Operations on the two do not wait for each other.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it cannot share the pipe.
    pub(crate) fn try_clone(&self) -> io::Result<Self> {
        Ok(Self { pipe: self.pipe.try_clone()?, finished: create_event()? })
    }

    /// Waits at most for `wait` until a client has connected to this side, which is the server's. One that has gone again counts too, because what it wrote can
    /// still be read.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`TimedOut`](io::ErrorKind::TimedOut) when nobody connected in time, and the operating system's error otherwise.
    #[expect(unsafe_code, reason = "waiting for a client is a call into kernel32, which Rust can only make as unsafe code")]
    pub(crate) fn wait_for_client(&mut self, wait: Duration) -> io::Result<()> {
        let result = self.transfer(wait, |pipe, operation| {
            // SAFETY: `transfer` returns only when the operation has finished, so the pipe and the operation live as long as it goes on.
            unsafe { ConnectNamedPipe(pipe, operation) }
        });
        match result {
            Err(error) if ![ERROR_PIPE_CONNECTED, ERROR_NO_DATA].into_iter().any(|code| is_code(&error, code)) => Err(error),
            Ok(_) | Err(_) => Ok(()),
        }
    }

    /// Ends the connection to the client. This side is the server's.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it cannot end the connection.
    #[expect(unsafe_code, reason = "ending a connection is a call into kernel32, which Rust can only make as unsafe code")]
    pub(crate) fn end(&self) -> io::Result<()> {
        // SAFETY: `self` owns the pipe, so it stays open during the call, which touches no memory of ours.
        let is_done = unsafe { DisconnectNamedPipe(self.pipe.as_raw_handle()) };
        if is_done == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }

    /// Returns the number of the process that has connected to this side, which is the server's.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it does not tell.
    #[expect(unsafe_code, reason = "asking who has connected to a pipe is a call into kernel32, which Rust can only make as unsafe code")]
    pub(crate) fn client_process_id(&self) -> io::Result<u32> {
        let mut process_id = 0;
        // SAFETY: `self` owns the pipe, so it stays open during the call, and `process_id` is writable.
        let is_done = unsafe { GetNamedPipeClientProcessId(self.pipe.as_raw_handle(), &raw mut process_id) };
        if is_done == 0 { Err(io::Error::last_os_error()) } else { Ok(process_id) }
    }

    /// Returns the number of the process that has made the pipe.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it does not tell.
    #[expect(unsafe_code, reason = "asking who has made a pipe is a call into kernel32, which Rust can only make as unsafe code")]
    pub(crate) fn server_process_id(&self) -> io::Result<u32> {
        let mut process_id = 0;
        // SAFETY: `self` owns the pipe, so it stays open during the call, and `process_id` is writable.
        let is_done = unsafe { GetNamedPipeServerProcessId(self.pipe.as_raw_handle(), &raw mut process_id) };
        if is_done == 0 { Err(io::Error::last_os_error()) } else { Ok(process_id) }
    }

    /// Reads what has arrived into `buffer`, as [`LocalConnection::read`](crate::LocalConnection::read) describes.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`TimedOut`](io::ErrorKind::TimedOut) when nothing arrived in time, and the operating system's error when it cannot read.
    #[expect(unsafe_code, reason = "reading that can be given up is a call into kernel32, which Rust can only make as unsafe code")]
    pub(crate) fn read(&mut self, buffer: &mut [u8], wait: Duration) -> io::Result<usize> {
        let length = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        let start = buffer.as_mut_ptr();
        let result = self.transfer(wait, |pipe, operation| {
            // SAFETY: `transfer` returns only when the operation has finished, so the pipe, the operation and `buffer`, which is writable for `length` bytes,
            // all live as long as it goes on.
            unsafe { ReadFile(pipe, start, length, ptr::null_mut(), operation) }
        });
        match result {
            Err(error) if [ERROR_BROKEN_PIPE, ERROR_PIPE_NOT_CONNECTED].into_iter().any(|code| is_code(&error, code)) => Ok(0),
            other => other,
        }
    }

    /// Writes all of `bytes`, as [`LocalConnection::write_all`](crate::LocalConnection::write_all) describes.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`TimedOut`](io::ErrorKind::TimedOut) when the bytes were not taken in time, and the operating system's error when it cannot
    /// write.
    #[expect(unsafe_code, reason = "writing that can be given up is a call into kernel32, which Rust can only make as unsafe code")]
    pub(crate) fn write_all(&mut self, bytes: &[u8], wait: Duration) -> io::Result<()> {
        let begin = Instant::now();
        let mut rest = bytes;
        while !rest.is_empty() {
            let length = u32::try_from(rest.len()).unwrap_or(u32::MAX);
            let count = self.transfer(wait.saturating_sub(begin.elapsed()), |pipe, operation| {
                // SAFETY: `transfer` returns only when the operation has finished, so the pipe, the operation and `rest`, which has `length` bytes, all live as
                // long as it goes on.
                unsafe { WriteFile(pipe, rest.as_ptr(), length, ptr::null_mut(), operation) }
            })?;
            rest = rest.get(count..).filter(|_| count > 0).ok_or(io::ErrorKind::WriteZero)?;
        }
        Ok(())
    }

    /// Lets `begin` begin an operation on the pipe, waits at most for `wait` until it has finished, and returns how many bytes it has moved. An operation that
    /// takes longer is given up. When this returns, the operating system no longer uses any memory of the operation.
    /// There is one operation at a time, because all share `finished`.
    #[expect(unsafe_code, reason = "finishing or giving up an operation is a call into kernel32, which Rust can only make as unsafe code")]
    fn transfer(&mut self, wait: Duration, begin: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32) -> io::Result<usize> {
        let pipe = self.pipe.as_raw_handle();
        let mut operation = OVERLAPPED { hEvent: self.finished.as_raw_handle(), ..Default::default() };
        let operation = &raw mut operation;
        if begin(pipe, operation) == 0 {
            let error = io::Error::last_os_error();
            if !is_code(&error, ERROR_IO_PENDING) {
                return Err(error);
            }
        }
        // An error here means that nobody knows whether the operation has finished, so it is given up as well.
        let has_finished = wait_for_handle(self.finished.as_handle(), u32::try_from(wait.as_millis()).unwrap_or(u32::MAX - 1)).unwrap_or(false);
        if !has_finished {
            // SAFETY: `self` owns the pipe, and `operation` lives until this function returns.
            let was_given_up = unsafe { CancelIoEx(pipe, operation) };
            if was_given_up == 0 {
                tracing::trace!("an operation on a named pipe finished just before it was given up");
            }
        }
        let mut count = 0;
        // SAFETY: `self` owns the pipe, and `operation` and `count` live until this function returns. The call waits until the operation has finished, which it
        // has already or does at once because it was given up.
        let result = unsafe { GetOverlappedResult(pipe, operation, &raw mut count, 1) };
        if result != 0 {
            return usize::try_from(count).map_err(io::Error::other);
        }
        let error = io::Error::last_os_error();
        Err(if is_code(&error, ERROR_OPERATION_ABORTED) { io::ErrorKind::TimedOut.into() } else { error })
    }
}

/// Returns whether `error` is the one that Windows numbers `code`.
fn is_code(error: &io::Error, code: u32) -> bool {
    error.raw_os_error().and_then(|number| u32::try_from(number).ok()) == Some(code)
}

/// Creates an event that stays set until an operation resets it.
#[expect(unsafe_code, reason = "creating an event is a call into kernel32, which Rust can only make as unsafe code")]
fn create_event() -> io::Result<OwnedHandle> {
    // SAFETY: Both pointers may be null: the event then has the usual access rights, no other program inherits the handle, and it has no name.
    let event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
    if event.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: The handle was just created, is not null, belongs to nobody else, and is closed with CloseHandle, as `OwnedHandle` does.
    Ok(unsafe { OwnedHandle::from_raw_handle(event) })
}
