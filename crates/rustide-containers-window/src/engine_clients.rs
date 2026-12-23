//! The [`EngineClients`] type and [`use_container_engine_clients`].

use std::time::Duration;

use gpui::{App, Global};

use crate::{ContainerEngineClient, EngineLimits, client_run::ClientRun};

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

    /// Returns the run of the client with `arguments` that reads a list, a description or a history (CONTAINERS-110, CONTAINERS-111).
    pub(crate) fn read(&self, arguments: Vec<String>) -> ClientRun {
        self.run(arguments, self.limits.read_time, false)
    }

    /// Returns the run of the client with `arguments` that reads a log, of which what was read is kept when it is longer than Rustide reads
    /// (CONTAINERS-111).
    pub(crate) fn log(&self, arguments: Vec<String>) -> ClientRun {
        self.run(arguments, self.limits.read_time, true)
    }

    /// Returns the run of the client with `arguments` that changes the engine and may take `time_limit` (CONTAINERS-110).
    pub(crate) fn act(&self, arguments: Vec<String>, time_limit: Duration) -> ClientRun {
        self.run(arguments, time_limit, false)
    }

    /// Returns the run of the client with `arguments`, kept to `time_limit` and to the sizes of the limits.
    fn run(&self, arguments: Vec<String>, time_limit: Duration, keeps_cut_output: bool) -> ClientRun {
        ClientRun {
            clients: self.clients.clone(),
            arguments,
            time_limit,
            output_limit: self.limits.output_bytes,
            error_limit: self.limits.error_bytes,
            keeps_cut_output,
        }
    }
}

/// Makes the Containers window of `app` read from the first of `clients` that can be started, and keep it to `limits`. The application calls this once with
/// [`ContainerEngineClient::from_environment`]; until then there is no client, and the window says so (CONTAINERS-016).
pub fn use_container_engine_clients(app: &mut App, clients: Vec<ContainerEngineClient>, limits: EngineLimits) {
    app.set_global(EngineClients { clients, limits });
}

/// Returns the clients that the Containers window of `app` tries, in their order: those that the application named with
/// [`use_container_engine_clients`], and none before that. A test asks this to see that nothing it made can run a program that it did not name.
pub fn container_engine_clients(app: &App) -> Vec<ContainerEngineClient> {
    EngineClients::of(app).clients
}
