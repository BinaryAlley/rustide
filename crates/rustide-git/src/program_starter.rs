//! The [`ProgramStarter`] trait: starting the file manager or a terminal for the repository's folder (GITREMOTE-022).

use std::{fmt, io, path::Path};

/// Starts the programs that the operating system uses to show a folder or open a terminal in it. [`SystemProgramStarter`] does it with the installed
/// operating system's programs. It has to be asked for: without a starter of its own a service starts nothing.
pub trait ProgramStarter: fmt::Debug + Send + Sync {
    /// Starts the system's file manager to show `folder`.
    ///
    /// # Errors
    ///
    /// Returns why the program could not be started.
    fn open_in_file_manager(&self, folder: &Path) -> io::Result<()>;

    /// Starts a terminal in `folder`.
    ///
    /// # Errors
    ///
    /// Returns why no terminal program could be started.
    fn open_in_terminal(&self, folder: &Path) -> io::Result<()>;

    /// Opens `url` in the system's browser (GITREMOTE-021).
    ///
    /// # Errors
    ///
    /// Returns why the browser could not be started.
    fn open_in_browser(&self, url: &str) -> io::Result<()>;
}

/// The programs of the operating system that this computer runs on.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemProgramStarter;

impl ProgramStarter for SystemProgramStarter {
    fn open_in_file_manager(&self, folder: &Path) -> io::Result<()> {
        rustide_platform::open_in_file_manager(folder)
    }

    fn open_in_terminal(&self, folder: &Path) -> io::Result<()> {
        rustide_platform::open_in_terminal(folder)
    }

    fn open_in_browser(&self, url: &str) -> io::Result<()> {
        rustide_platform::open_url(url)
    }
}

/// Starts nothing, and says so. A service has it until it is given something else.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct NoProgramStarter;

impl NoProgramStarter {
    /// Returns why no program is started.
    fn refusal() -> io::Error {
        io::Error::new(io::ErrorKind::Unsupported, "this Rustide starts no other programs")
    }
}

impl ProgramStarter for NoProgramStarter {
    fn open_in_file_manager(&self, _: &Path) -> io::Result<()> {
        Err(Self::refusal())
    }

    fn open_in_terminal(&self, _: &Path) -> io::Result<()> {
        Err(Self::refusal())
    }

    fn open_in_browser(&self, _: &str) -> io::Result<()> {
        Err(Self::refusal())
    }
}
