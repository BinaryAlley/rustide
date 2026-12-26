//! The [`ProjectCreationOptions`] type.

use std::{fmt, path::PathBuf, sync::Arc, time::Duration};

use rustide_workspace::{HostConnection, HostLaunchOptions, WorkspaceError};

/// How long a host gets to end by itself before it is ended by force (NEWPROJ-095).
const DEFAULT_END_LIMIT: Duration = Duration::from_secs(2);

/// Starts the process of one request, which lists kinds of projects or creates a project, and returns the connection to it. It is called on a thread of that
/// work.
pub(crate) type ProjectHostConnector = Arc<dyn Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync>;

/// How kinds of projects are listed and projects are created.
#[derive(Clone)]
pub struct ProjectCreationOptions {
    /// What starts the process of one request.
    pub(crate) connect: ProjectHostConnector,
    /// The folder of Rustide's for what is remembered about the kinds (NEWPROJ-081).
    pub(crate) cache_folder: PathBuf,
    /// The folder in which the .NET SDK keeps which kinds the user installed, if there is one. Agents never get these kinds (NEWPROJ-097).
    pub(crate) user_settings_folder: Option<PathBuf>,
    /// How long a host gets to end by itself.
    pub(crate) end_limit: Duration,
    /// Where the dialog puts new solutions until the user has chosen a place, if one is known.
    pub(crate) projects_folder: Option<PathBuf>,
    /// The folder of the file that keeps what the next dialog begins with, or `None` when that lasts only as long as Rustide runs.
    pub(crate) choices_folder: Option<PathBuf>,
}

impl ProjectCreationOptions {
    /// Creates options that use the host that `host_options` start, in a process of its own for each request (NEWPROJ-080), with the folders of
    /// [`Self::with_connection`].
    pub fn new(host_options: HostLaunchOptions, cache_folder: PathBuf, user_settings_folder: Option<PathBuf>) -> Self {
        let project_options = host_options.for_projects();
        Self::with_connection(move || project_options.spawn(), cache_folder, user_settings_folder)
    }

    /// Creates options that get the connection to the process of each request from `connect`, which is called on a background thread. What is remembered about
    /// the kinds goes to `cache_folder`, and the kinds that the user installed are read from `user_settings_folder`.
    pub fn with_connection(
        connect: impl Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync + 'static,
        cache_folder: PathBuf,
        user_settings_folder: Option<PathBuf>,
    ) -> Self {
        Self { connect: Arc::new(connect), cache_folder, user_settings_folder, end_limit: DEFAULT_END_LIMIT, projects_folder: None, choices_folder: None }
    }

    /// Returns the options with `limit` as the time that a host gets to end by itself before it is ended by force. It is two seconds otherwise.
    #[must_use]
    pub fn with_end_limit(mut self, limit: Duration) -> Self {
        self.end_limit = limit;
        self
    }

    /// Returns the options with `folder` as the place where the dialog puts new solutions until the user has chosen another one (NEWPROJ-104).
    #[must_use]
    pub fn with_projects_folder(mut self, folder: PathBuf) -> Self {
        self.projects_folder = Some(folder);
        self
    }

    /// Returns the options with `folder` as the one in which the places and kinds that were used last are kept (NEWPROJ-113). It is to be closed to AI agents,
    /// as the folder of the settings is.
    #[must_use]
    pub fn with_choices_folder(mut self, folder: PathBuf) -> Self {
        self.choices_folder = Some(folder);
        self
    }

    /// Returns the folder with the user's kinds as a request names it, or nothing when the request `is_for_agent` (NEWPROJ-097).
    pub(crate) fn user_settings_folder_for(&self, is_for_agent: bool) -> Option<String> {
        self.user_settings_folder.as_ref().filter(|_| !is_for_agent).map(|folder| folder.to_string_lossy().into_owned())
    }
}

impl fmt::Debug for ProjectCreationOptions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProjectCreationOptions")
            .field("cache_folder", &self.cache_folder)
            .field("user_settings_folder", &self.user_settings_folder)
            .field("end_limit", &self.end_limit)
            .field("projects_folder", &self.projects_folder)
            .field("choices_folder", &self.choices_folder)
            .finish_non_exhaustive()
    }
}
