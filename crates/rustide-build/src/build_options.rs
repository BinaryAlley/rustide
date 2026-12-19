//! The [`BuildOptions`] type.

use std::{fmt, sync::Arc, time::Duration};

use rustide_workspace::{HostConnection, HostLaunchOptions, WorkspaceError};

/// How long a cancelled build gets to end by itself (BUILD-041).
const DEFAULT_CANCEL_LIMIT: Duration = Duration::from_secs(5);

/// Starts the process of one build and returns the connection to it. It is called on a thread of the build.
pub(crate) type BuildConnector = Arc<dyn Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync>;

/// How builds are run.
#[derive(Clone)]
pub struct BuildOptions {
    /// What starts the process of a build.
    pub(crate) connect: BuildConnector,
    /// How long a cancelled build gets to end by itself.
    pub(crate) cancel_limit: Duration,
}

impl BuildOptions {
    /// Creates options that build with the host that `host_options` start, in a process of its own for each build.
    pub fn new(host_options: HostLaunchOptions) -> Self {
        let build_options = host_options.for_builds();
        Self::with_connection(move || build_options.spawn())
    }

    /// Creates options that get the connection to the process of each build from `connect`, which is called on a background thread.
    pub fn with_connection(connect: impl Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync + 'static) -> Self {
        Self { connect: Arc::new(connect), cancel_limit: DEFAULT_CANCEL_LIMIT }
    }

    /// Returns the options with `limit` as the time that a cancelled build gets to end by itself, before it is ended by force. It is five seconds otherwise.
    #[must_use]
    pub fn with_cancel_limit(mut self, limit: Duration) -> Self {
        self.cancel_limit = limit;
        self
    }
}

impl fmt::Debug for BuildOptions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("BuildOptions").field("cancel_limit", &self.cancel_limit).finish_non_exhaustive()
    }
}
