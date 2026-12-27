//! The repository's development tasks, run as `cargo xtask <task>`.

mod budget;
mod budget_result;
mod crate_role;
mod layer;
mod layer_violation;
mod package_dependency;
mod perf;
mod reference_files;
mod task;
mod workspace_metadata;
mod workspace_package;

pub(crate) use crate_role::CrateRole;
pub use layer::Layer;
pub use layer_violation::{LayerViolation, find_layer_violations};
pub(crate) use package_dependency::PackageDependency;
pub use task::{run_command_line, run_task};
pub use workspace_metadata::WorkspaceMetadata;
pub(crate) use workspace_package::WorkspacePackage;
