//! The [`NamedPipeListener`] type.

use std::{
    io, mem,
    os::windows::io::{FromRawHandle as _, OwnedHandle},
    path::{Path, PathBuf},
    process, ptr,
    time::Duration,
};

use windows_sys::Win32::{
    Foundation::{INVALID_HANDLE_VALUE, LocalFree},
    Security::{
        Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
        PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
    },
    Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX},
    System::Pipes::{CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES},
};

use crate::{
    local_connection::named_pipe::NamedPipe,
    process_handle::open_process,
    process_user::{user_of, user_text},
};

/// How many bytes a pipe holds in each direction.
const PIPE_SIZE: u32 = 65_536;

/// The server's side of a named pipe, to which any number of programs can connect.
#[derive(Debug)]
pub(crate) struct NamedPipeListener {
    /// Where it listens.
    path: PathBuf,
    /// The end that the next program connects to. There is always one, so that the name stays taken.
    next: NamedPipe,
}

impl NamedPipeListener {
    /// Starts to listen at `path`, where no pipe may be yet.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it cannot create the pipe.
    pub(crate) fn start(path: &Path) -> io::Result<Self> {
        Ok(Self { next: create_pipe(path, FILE_FLAG_FIRST_PIPE_INSTANCE)?, path: path.to_path_buf() })
    }

    /// Waits for the next program, as [`LocalListener::accept`](crate::LocalListener::accept) describes.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`TimedOut`](io::ErrorKind::TimedOut) when nobody connected in time, and the operating system's error otherwise.
    pub(crate) fn accept(&mut self, wait: Duration) -> io::Result<NamedPipe> {
        self.next.wait_for_client(wait)?;
        Ok(mem::replace(&mut self.next, create_pipe(&self.path, 0)?))
    }
}

/// Creates one end of the pipe at `path`, to which only this user has rights. `flags` are added to those that every end has.
#[expect(unsafe_code, reason = "creating a named pipe is a call into kernel32, which Rust can only make as unsafe code")]
fn create_pipe(path: &Path, flags: u32) -> io::Result<NamedPipe> {
    let path_units: Vec<u16> = path.to_string_lossy().encode_utf16().chain([0]).collect();
    let rights = OwnRights::new()?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).map_err(io::Error::other)?,
        lpSecurityDescriptor: rights.descriptor,
        bInheritHandle: 0,
    };
    let (access, mode) = (PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | flags, PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS);
    // SAFETY: `path_units` ends with a zero, and it, `attributes` and the descriptor in them live during the call.
    let pipe = unsafe { CreateNamedPipeW(path_units.as_ptr(), access, mode, PIPE_UNLIMITED_INSTANCES, PIPE_SIZE, PIPE_SIZE, 0, &raw const attributes) };
    if pipe == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: The handle was just created, is valid, belongs to nobody else, and is closed with CloseHandle, as `OwnedHandle` does.
    NamedPipe::from_server_end(unsafe { OwnedHandle::from_raw_handle(pipe) })
}

/// The rights to something that the user has alone, as the operating system takes them.
struct OwnRights {
    /// The descriptor, which the operating system has allocated.
    descriptor: PSECURITY_DESCRIPTOR,
}

impl OwnRights {
    /// Returns the rights of the user that this process runs for: all of them, and none for anybody else, also not by inheritance.
    #[expect(unsafe_code, reason = "writing down rights is a call into advapi32, which Rust can only make as unsafe code")]
    fn new() -> io::Result<Self> {
        let user = user_text(&user_of(&open_process(process::id())?)?)?;
        let text: Vec<u16> = format!("D:P(A;;FA;;;{user})").encode_utf16().chain([0]).collect();
        let mut descriptor = ptr::null_mut();
        // SAFETY: `text` ends with a zero and lives during the call, `descriptor` is writable, and the size may be left out.
        let is_done = unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(text.as_ptr(), SDDL_REVISION_1, &raw mut descriptor, ptr::null_mut()) };
        if is_done == 0 { Err(io::Error::last_os_error()) } else { Ok(Self { descriptor }) }
    }
}

impl Drop for OwnRights {
    #[expect(unsafe_code, reason = "freeing the memory of rights is a call into kernel32, which Rust can only make as unsafe code")]
    fn drop(&mut self) {
        // SAFETY: The descriptor was allocated for this value alone, which frees it once and does not use it any more.
        let left = unsafe { LocalFree(self.descriptor) };
        if !left.is_null() {
            tracing::debug!(error = %io::Error::last_os_error(), "the memory of the rights to a pipe was not freed");
        }
    }
}
