//! Getting projects into solutions: creating one with a new solution or for the open one, and File > Add > Existing Project, with their commands for AI agents
//! and their states.
//!
//! The behavior is specified in `specs/shell/new-project.md`. The files of a new project are written by a language host of its own; this crate says when that
//! may happen and for whom, asks about unsaved work, takes away what a creation leaves that breaks off, and brings the project into its solution. The text of
//! the solution file is changed by [`rustide_workspace::AddedProject`].

mod addition_log;
mod addition_run;
mod choices_keeper;
mod creation_ground;
mod creation_log;
mod creation_run;
mod description_widths;
mod dialog_commands;
mod dialog_form;
mod dialog_state;
mod dialog_window;
mod error;
mod failure_message;
#[cfg(test)]
#[path = "../tests/fixtures/fixtures.rs"]
mod fixtures;
mod followed_creation;
mod host_sentence;
mod kind_card;
mod kind_filters;
mod kind_listings;
mod kind_name;
mod kind_page;
mod kind_page_view;
mod kind_request;
mod kind_row;
mod kind_rows;
mod kind_search;
mod kind_state;
mod new_project;
mod new_project_dialog;
mod open_solution_work;
mod option_page;
mod option_page_view;
mod page_part;
mod place_page;
mod place_page_view;
mod place_question;
mod plain_folder;
mod project_additions;
mod project_creation;
mod project_creation_options;
mod project_creations;
mod project_host;
mod project_work;
mod remembered_choices;
mod remembered_creations;
mod remembered_kinds;
mod remembered_options;
mod remembered_places;
mod solution_writing;
mod stop_signal;
mod usual_kind;
mod wanted_creation;
mod wanted_project;

pub use new_project::register_new_project;
pub use project_additions::{ProjectPicker, ProjectTaker};
pub use project_creation::register_project_creation;
pub use project_creation_options::ProjectCreationOptions;
