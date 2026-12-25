//! The [`LocalServer`] type.

#[cfg(unix)]
use std::{
    env, fs,
    os::unix::net::{UnixListener, UnixStream},
};
#[cfg(windows)]
use std::{
    fs::File,
    os::windows::io::{FromRawHandle as _, OwnedHandle},
    ptr,
};
use std::{
    io,
    path::{Path, PathBuf},
    process,
};

#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    Storage::FileSystem::PIPE_ACCESS_DUPLEX,
    System::Pipes::{CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE},
};

/// How many bytes the pipe of a [`LocalServer`] holds in each direction.
#[cfg(windows)]
const PIPE_SIZE: u32 = 4_096;

/// Something that a [`LocalConnection`](crate::LocalConnection) can connect to once: a named pipe on Windows and a socket in the temporary folder elsewhere.
#[derive(Debug)]
pub struct LocalServer {
    /// Where it listens.
    path: PathBuf,
    /// The pipe.
    #[cfg(windows)]
    pipe: File,
    /// The socket.
    #[cfg(unix)]
    listener: UnixListener,
}

#[cfg(windows)]
impl LocalServer {
    /// Starts to listen under the name `name`.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the pipe cannot be created.
    #[expect(unsafe_code, reason = "creating a named pipe is a call into kernel32, which Rust can only make as unsafe code")]
    pub fn start_called(name: &str) -> io::Result<Self> {
        let path = PathBuf::from(format!(r"\\.\pipe\{name}"));
        let path_units: Vec<u16> = path.to_string_lossy().encode_utf16().chain([0]).collect();
        let mode = PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS;
        // SAFETY: `path_units` ends with a zero and lives during the call, and the security attributes may be null.
        let pipe = unsafe { CreateNamedPipeW(path_units.as_ptr(), PIPE_ACCESS_DUPLEX, mode, 1, PIPE_SIZE, PIPE_SIZE, 0, ptr::null()) };
        if pipe == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: The handle was just created, is valid, belongs to nobody else, and is closed with CloseHandle, as `OwnedHandle` does.
        let pipe = unsafe { OwnedHandle::from_raw_handle(pipe) };
        Ok(Self { path, pipe: File::from(pipe) })
    }

    /// Returns the server's side of the connection. The client has to be connected already.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the pipe cannot be shared.
    pub fn accept(&self) -> io::Result<File> {
        self.pipe.try_clone()
    }
}

#[cfg(unix)]
impl LocalServer {
    /// Starts to listen under the name `name`.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the socket cannot be created.
    pub fn start_called(name: &str) -> io::Result<Self> {
        let path = env::temp_dir().join(name);
        Ok(Self { listener: UnixListener::bind(&path)?, path })
    }

    /// Returns the server's side of the connection. The client has to be connected already.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when there is no connection.
    pub fn accept(&self) -> io::Result<UnixStream> {
        self.listener.accept().map(|(stream, _)| stream)
    }
}

impl LocalServer {
    /// Starts to listen under the name of this process. One test process has one such server at a time.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the pipe or the socket cannot be created.
    pub fn start() -> io::Result<Self> {
        Self::start_called(&format!("rustide-test-{}", process::id()))
    }

    /// Returns where the server listens.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(unix)]
impl Drop for LocalServer {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.path) {
            tracing::debug!(%error, "the socket of a test could not be deleted");
        }
    }
}
