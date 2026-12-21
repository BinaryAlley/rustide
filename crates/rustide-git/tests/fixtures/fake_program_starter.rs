//! The [`FakeProgramStarter`] type.

use std::{
    io,
    path::{Path, PathBuf},
};

use parking_lot::Mutex;

use crate::ProgramStarter;

/// What a stand-in started: whether it was the file manager or a terminal, and the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartedProgram {
    /// The folder it was started for.
    pub folder: PathBuf,
    /// Whether it was the file manager, or a terminal otherwise.
    pub is_file_manager: bool,
}

/// A [`ProgramStarter`] that records what it was asked to start and starts nothing; it can be told to fail (GITREMOTE-022).
#[derive(Debug, Default)]
pub struct FakeProgramStarter {
    /// What it was asked to start.
    started: Mutex<Vec<StartedProgram>>,
    /// The reason the file manager fails with, if it does.
    file_manager_error: Mutex<Option<String>>,
    /// The reason the terminal fails with, if it does.
    terminal_error: Mutex<Option<String>>,
    /// The addresses that it opened in a browser.
    opened_urls: Mutex<Vec<String>>,
    /// The reason the browser fails with, if it does.
    browser_error: Mutex<Option<String>>,
}

impl FakeProgramStarter {
    /// Returns the programs that were started, in order.
    pub fn started(&self) -> Vec<StartedProgram> {
        self.started.lock().clone()
    }

    /// Makes the file manager fail with `reason` from now on.
    pub fn refuse_file_manager(&self, reason: &str) {
        *self.file_manager_error.lock() = Some(reason.to_owned());
    }

    /// Makes the terminal fail with `reason` from now on.
    pub fn refuse_terminal(&self, reason: &str) {
        *self.terminal_error.lock() = Some(reason.to_owned());
    }

    /// Returns the addresses that were opened in a browser, in order.
    pub fn opened_urls(&self) -> Vec<String> {
        self.opened_urls.lock().clone()
    }

    /// Makes the browser fail with `reason` from now on.
    pub fn refuse_browser(&self, reason: &str) {
        *self.browser_error.lock() = Some(reason.to_owned());
    }
}

impl ProgramStarter for FakeProgramStarter {
    fn open_in_file_manager(&self, folder: &Path) -> io::Result<()> {
        if let Some(reason) = self.file_manager_error.lock().clone() {
            return Err(io::Error::other(reason));
        }
        self.record(folder, true);
        Ok(())
    }

    fn open_in_terminal(&self, folder: &Path) -> io::Result<()> {
        if let Some(reason) = self.terminal_error.lock().clone() {
            return Err(io::Error::other(reason));
        }
        self.record(folder, false);
        Ok(())
    }

    fn open_in_browser(&self, url: &str) -> io::Result<()> {
        if let Some(reason) = self.browser_error.lock().clone() {
            return Err(io::Error::other(reason));
        }
        self.opened_urls.lock().push(url.to_owned());
        Ok(())
    }
}

impl FakeProgramStarter {
    /// Records that the program for `folder` was started.
    fn record(&self, folder: &Path, is_file_manager: bool) {
        self.started.lock().push(StartedProgram { folder: folder.to_path_buf(), is_file_manager });
    }
}
