//! Getting projects into the open solution: File > Add > Existing Project, with its command for AI agents and its state.
//!
//! The behavior is specified in `specs/shell/new-project.md`. The text of the solution file is changed by [`rustide_workspace::AddedProject`]; this crate says
//! when that may happen and for whom, asks about unsaved edits, and brings the project into the open solution.

mod addition_log;
mod addition_run;
mod error;
mod new_project;
mod project_additions;
mod project_creation;
mod project_creation_options;
mod wanted_project;

pub use new_project::register_new_project;
pub use project_additions::{ProjectPicker, ProjectTaker};
pub use project_creation::register_project_creation;
pub use project_creation_options::ProjectCreationOptions;
