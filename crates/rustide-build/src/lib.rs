//! Building the open solution: the build commands, the running build, and what it adds to the Output window and the Error List.
//!
//! The feature plugs into the shell like any other. It registers its commands and states, writes to its output through the output service and reports errors
//! through the Error List service. Those two belong to the shell, because other features write to them too; nothing here is needed for them to work.
//!
//! Each build runs in a process of its own, which is started for that build and ends with it. A build that hangs or crashes therefore never reaches the
//! language services, and nothing it started stays behind.

mod build_commands;
mod build_ending;
mod build_lines;
mod build_options;
mod build_record;
mod build_reporter;
mod build_run;
mod build_service;
mod build_state;
mod ended_build;
mod maximum_parallel_projects;
mod project_record;

pub use build_options::BuildOptions;
pub use build_service::register_build;
