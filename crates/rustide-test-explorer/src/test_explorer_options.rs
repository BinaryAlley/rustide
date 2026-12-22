//! The [`TestExplorerOptions`] type.

use std::{fmt, sync::Arc, time::Duration};

use rustide_workspace::{HostConnection, HostLaunchOptions, WorkspaceError};

/// How long a host that was asked to stop gets to say that it has (TESTEXP-039).
const DEFAULT_CANCEL_LIMIT: Duration = Duration::from_secs(2);

/// Starts the process that finds or runs tests once, and returns the connection to it. It is called on a thread of that work.
pub(crate) type TestHostConnector = Arc<dyn Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync>;

/// How tests are found and run.
#[derive(Clone)]
pub struct TestExplorerOptions {
    /// What starts the process of one request.
    pub(crate) connect: TestHostConnector,
    /// How long a host that was asked to stop gets to say that it has, before it is ended by force.
    pub(crate) cancel_limit: Duration,
}

impl TestExplorerOptions {
    /// Creates options that find and run tests with the host that `host_options` start, in a process of its own for each time (TESTEXP-038).
    pub fn new(host_options: HostLaunchOptions) -> Self {
        let test_options = host_options.for_tests();
        Self::with_connection(move || test_options.spawn())
    }

    /// Creates options that get the connection to the process of each request from `connect`, which is called on a background thread.
    pub fn with_connection(connect: impl Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync + 'static) -> Self {
        Self { connect: Arc::new(connect), cancel_limit: DEFAULT_CANCEL_LIMIT }
    }

    /// Returns the options with `limit` as the time that a host which was asked to stop gets before it is ended by force. It is two seconds otherwise.
    #[must_use]
    pub fn with_cancel_limit(mut self, limit: Duration) -> Self {
        self.cancel_limit = limit;
        self
    }
}

impl fmt::Debug for TestExplorerOptions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TestExplorerOptions").field("cancel_limit", &self.cancel_limit).finish_non_exhaustive()
    }
}
