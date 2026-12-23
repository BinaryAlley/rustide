//! The Containers tool window: the containers and images of the container engine on this computer, read with the engine's command-line client
//! (specs/containers/containers-window.md).

mod clean_text;
mod client_run;
mod container_description;
mod container_engine_client;
mod container_entry;
mod container_log;
mod containers_permissions;
mod containers_questions;
mod containers_service;
mod containers_settings;
mod containers_view;
mod containers_window;
mod detail_columns;
mod detail_part;
mod detail_rows;
mod detail_tab;
mod detail_table;
mod engine_action;
mod engine_clients;
mod engine_commands;
mod engine_json;
mod engine_limits;
mod engine_names;
mod error;
#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod image_description;
mod image_entry;
mod list_row;
mod list_rows;
mod list_tab;
mod listing;
mod operation_log;
mod read_state;
mod read_status;
mod running_client;
mod running_read;
mod selection;
mod service_actions;
mod service_commands;
mod service_state;
mod shown_rows;
mod window_commands;
mod window_controls;

pub use container_engine_client::ContainerEngineClient;
pub use containers_permissions::{READ_CONTAINER_CONTENTS, REMOVE_CONTAINERS_AND_IMAGES, RUN_CONTAINERS};
pub use containers_window::{CONTAINERS_WINDOW, register_containers_window};
pub use engine_clients::{container_engine_clients, use_container_engine_clients};
pub use engine_limits::EngineLimits;
