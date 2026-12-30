//! Showing folders in the file manager of the user and opening terminals in them: the [`FolderOpener`] trait and [`FolderPrograms`], which holds the one in
//! use.

use std::{
    fmt, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Global, Task};

/// Starts the programs of the operating system for a folder. [`SystemFolderOpener`] is the one of the desktop. It has to be asked for with
/// [`FolderPrograms::use_opener`]: without one nothing is started, so that no test opens a window.
pub trait FolderOpener: fmt::Debug + Send + Sync {
    /// Starts `program` for `folder`, which exists. Called on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why the program was not started.
    fn open(&self, program: FolderProgram, folder: &Path) -> io::Result<()>;
}

/// A program of the operating system that is started for a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderProgram {
    /// The file manager, which shows the folder.
    FileManager,
    /// A terminal, which begins in the folder.
    Terminal,
}

/// Starts the programs that the operating system has for folders.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemFolderOpener;

impl FolderOpener for SystemFolderOpener {
    fn open(&self, program: FolderProgram, folder: &Path) -> io::Result<()> {
        match program {
            FolderProgram::FileManager => rustide_platform::open_in_file_manager(folder),
            FolderProgram::Terminal => rustide_platform::open_in_terminal(folder),
        }
    }
}

/// What starts programs for the folders that commands in Rustide name.
#[derive(Debug)]
pub struct FolderPrograms(Arc<dyn FolderOpener>);

impl Global for FolderPrograms {}

impl FolderPrograms {
    /// Lets `opener` start the programs from now on.
    pub fn use_opener(app: &mut App, opener: Arc<dyn FolderOpener>) {
        app.set_global(Self(opener));
    }

    /// Starts `program` for each of `folders` in the background, in their order. The task tells how that ended: with the first folder that is not there or
    /// that the program was not started for, after which none is tried.
    ///
    /// # Errors
    ///
    /// Returns that nothing can start programs here.
    pub fn open(app: &App, program: FolderProgram, folders: Vec<PathBuf>) -> Result<Task<io::Result<()>>, String> {
        let opener = app.try_global::<Self>().map(|programs| Arc::clone(&programs.0)).ok_or_else(|| "Folders cannot be opened here.".to_owned())?;
        Ok(app.background_executor().spawn(async move {
            for folder in folders {
                // A file manager shows some other folder in the place of one that is not there, without saying so.
                if !folder.is_dir() {
                    return Err(io::Error::new(io::ErrorKind::NotFound, format!("there is no folder {}", folder.display())));
                }
                opener.open(program, &folder)?;
            }
            Ok(())
        }))
    }
}
