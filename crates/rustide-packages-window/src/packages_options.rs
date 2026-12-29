//! The [`PackagesOptions`] type.

use std::{fmt, sync::Arc};

use rustide_workspace::{HostConnection, HostLaunchOptions, WorkspaceError};

/// Starts a host for packages and returns the connection to it. It is called on a background thread.
pub(crate) type PackageHostConnector = Arc<dyn Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync>;

/// How the NuGet windows get to the host that asks about packages.
#[derive(Clone)]
pub struct PackagesOptions {
    /// What starts the host.
    pub(crate) connect: PackageHostConnector,
}

impl PackagesOptions {
    /// Creates options that use the host that `host_options` start, in a process of its own that all windows share (NUGET-046).
    pub fn new(host_options: HostLaunchOptions) -> Self {
        let package_options = host_options.for_packages();
        Self::with_connection(move || package_options.spawn())
    }

    /// Creates options that get the connection to each host from `connect`, which is called on a background thread.
    pub fn with_connection(connect: impl Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync + 'static) -> Self {
        Self { connect: Arc::new(connect) }
    }
}

impl fmt::Debug for PackagesOptions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("PackagesOptions").finish_non_exhaustive()
    }
}
