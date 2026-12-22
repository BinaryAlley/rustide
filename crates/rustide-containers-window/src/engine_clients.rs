//! The [`EngineClients`] type and [`use_container_engine_clients`].

use gpui::{App, Global};

use crate::{ContainerEngineClient, EngineLimits};

/// The clients that Rustide tries, in their order, and the limits it keeps them to. Until the application says which ones there are, there is none, so that
/// nothing starts a program by itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct EngineClients {
    /// The clients, the first one first.
    pub(crate) clients: Vec<ContainerEngineClient>,
    /// The limits for each of them.
    pub(crate) limits: EngineLimits,
}

impl Global for EngineClients {}

impl EngineClients {
    /// Returns the clients of `app` and their limits.
    pub(crate) fn of(app: &App) -> Self {
        app.try_global::<Self>().cloned().unwrap_or_default()
    }
}

/// Makes the Containers window of `app` read from the first of `clients` that can be started, and keep it to `limits`. The application calls this once with
/// [`ContainerEngineClient::installed`]; until then there is no client, and the window says so (CONTAINERS-016).
pub fn use_container_engine_clients(app: &mut App, clients: Vec<ContainerEngineClient>, limits: EngineLimits) {
    app.set_global(EngineClients { clients, limits });
}
