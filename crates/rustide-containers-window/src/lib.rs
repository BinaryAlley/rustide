//! The Containers tool window: the containers and images of the container engine on this computer, read with the engine's command-line client
//! (specs/containers/containers-window.md).

mod clean_text;
mod client_run;
mod container_description;
mod container_engine_client;
mod container_entry;
mod container_log;
mod containers_permissions;
mod containers_window;
mod detail_table;
mod engine_clients;
mod engine_json;
mod engine_limits;
mod engine_names;
mod error;
#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod image_description;
mod image_entry;
mod listing;
mod running_client;
mod window_commands;

pub use container_engine_client::ContainerEngineClient;
pub use containers_permissions::{READ_CONTAINER_CONTENTS, REMOVE_CONTAINERS_AND_IMAGES, RUN_CONTAINERS};
pub use containers_window::{CONTAINERS_WINDOW, register_containers_window};
pub use engine_clients::use_container_engine_clients;
pub use engine_limits::EngineLimits;
