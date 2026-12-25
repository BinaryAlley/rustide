//! The [`GitServiceOptions`] type.

use std::{path::PathBuf, sync::Arc};

use rustide_platform::{FolderWatch, FolderWatchEvents};

use crate::{
    AuthorImageDownloader, GitProgram, OperationRunner, ProgramStarter, RepositoryReader, SystemProgramStarter,
    author_image_downloader::SystemAuthorImageDownloader, program_starter::NoProgramStarter,
};

/// The name of the folder for unfinished commit messages in Rustide's configuration folder (GITCHANGES-031).
const MESSAGE_FOLDER: &str = "commit-messages";

/// What a [`GitService`](crate::GitService) works with.
#[derive(Debug)]
pub struct GitServiceOptions {
    /// What reads the repository.
    pub(crate) reader: Arc<dyn RepositoryReader>,
    /// What changes the repository. Without one, the service only reads.
    pub(crate) operation_runner: Option<Arc<dyn OperationRunner>>,
    /// The folder that keeps unfinished commit messages from one run to the next. Without one, they end with Rustide.
    pub(crate) message_folder: Option<PathBuf>,
    /// What follows the repository's folders. Without one, the service starts its own.
    pub(crate) folder_watch: Option<(FolderWatch, FolderWatchEvents)>,
    /// What starts the file manager, a terminal and the browser.
    pub(crate) program_starter: Arc<dyn ProgramStarter>,
    /// What downloads the pictures of commit authors. Without one, authors show circles with their initials.
    pub(crate) author_image_downloader: Option<Arc<dyn AuthorImageDownloader>>,
}

impl GitServiceOptions {
    /// Creates the options of a service that reads with `reader`. It starts no program of the operating system until [`Self::with_program_starter`] gives it
    /// something for that, so that no test opens windows on the desktop of whoever runs it.
    pub fn new(reader: Arc<dyn RepositoryReader>) -> Self {
        Self {
            reader,
            operation_runner: None,
            message_folder: None,
            folder_watch: None,
            program_starter: Arc::new(NoProgramStarter),
            author_image_downloader: None,
        }
    }

    /// Creates the options of a service that works with the Git program on this computer and keeps what it has to remember in Rustide's configuration folder,
    /// if there is one. Every Rustide that is no test uses these.
    pub fn for_installed_git(configuration_folder: Option<PathBuf>) -> Self {
        let program = Arc::new(GitProgram::from_environment());
        let options = Self::new(Arc::<GitProgram>::clone(&program))
            .with_operation_runner(program)
            .with_program_starter(Arc::new(SystemProgramStarter))
            .with_author_image_downloader(Arc::new(SystemAuthorImageDownloader));
        match configuration_folder {
            Some(folder) => options.with_message_folder(folder.join(MESSAGE_FOLDER)),
            None => options,
        }
    }

    /// Returns the options of a service that changes repositories with `runner`.
    #[must_use]
    pub fn with_operation_runner(mut self, runner: Arc<dyn OperationRunner>) -> Self {
        self.operation_runner = Some(runner);
        self
    }

    /// Returns the options of a service that keeps unfinished commit messages in `folder`, which need not exist (GITCHANGES-031).
    #[must_use]
    pub fn with_message_folder(mut self, folder: PathBuf) -> Self {
        self.message_folder = Some(folder);
        self
    }

    /// Returns the options of a service that follows folders with `watch`, whose events are `events`.
    #[must_use]
    pub fn with_folder_watch(mut self, watch: FolderWatch, events: FolderWatchEvents) -> Self {
        self.folder_watch = Some((watch, events));
        self
    }

    /// Returns the options of a service that starts the file manager, terminals and the browser with `starter`.
    #[must_use]
    pub fn with_program_starter(mut self, starter: Arc<dyn ProgramStarter>) -> Self {
        self.program_starter = starter;
        self
    }

    /// Returns the options of a service that downloads the pictures of commit authors with `downloader` (GITHISTORY-035).
    #[must_use]
    pub fn with_author_image_downloader(mut self, downloader: Arc<dyn AuthorImageDownloader>) -> Self {
        self.author_image_downloader = Some(downloader);
        self
    }
}

#[cfg(test)]
#[path = "../tests/unit/git_service_options.rs"]
mod tests;
