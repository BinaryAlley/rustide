//! The [`GitServiceOptions`] type.

use std::sync::Arc;

use rustide_platform::{FolderWatch, FolderWatchEvents};

use crate::RepositoryReader;

/// What a [`GitService`](crate::GitService) works with.
#[derive(Debug)]
pub struct GitServiceOptions {
    /// What reads the repository.
    pub(crate) reader: Arc<dyn RepositoryReader>,
    /// What follows the repository's folders. Without one, the service starts its own.
    pub(crate) folder_watch: Option<(FolderWatch, FolderWatchEvents)>,
}

impl GitServiceOptions {
    /// Creates the options of a service that reads with `reader`.
    pub fn new(reader: Arc<dyn RepositoryReader>) -> Self {
        Self { reader, folder_watch: None }
    }

    /// Returns the options of a service that follows folders with `watch`, whose events are `events`.
    #[must_use]
    pub fn with_folder_watch(mut self, watch: FolderWatch, events: FolderWatchEvents) -> Self {
        self.folder_watch = Some((watch, events));
        self
    }
}
