//! The Containers tool window: the containers and images of the container engine on this computer, read with the engine's command-line client
//! (specs/containers/containers-window.md).

mod container_engine_client;
mod containers_permissions;
mod containers_window;
mod engine_clients;
mod engine_limits;
#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod window_commands;

pub use container_engine_client::ContainerEngineClient;
pub use containers_permissions::{READ_CONTAINER_CONTENTS, REMOVE_CONTAINERS_AND_IMAGES, RUN_CONTAINERS};
pub use containers_window::{CONTAINERS_WINDOW, register_containers_window};
pub use engine_clients::use_container_engine_clients;
pub use engine_limits::EngineLimits;
