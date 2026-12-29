//! The page with the properties of a project: a document on which the settings of the project file are changed without editing the file.
//!
//! One table says which rows there are ([`property_table`]); nothing else knows a single row. What a page shows is in a page model, which knows nothing of
//! windows, so that everything works headless. The [`ProjectPropertiesService`] has the open ones and knows on which of them the commands act. The behavior is
//! specified in `specs/projects/project-properties.md`.

mod navigation_view;
mod package_license;
mod package_rows;
mod packed_file;
mod page_changes;
mod page_content;
mod page_usings;
mod project_file;
mod properties_commands;
mod properties_document;
mod properties_page;
mod properties_service;
mod property_change;
mod property_row;
mod property_table;
mod row_view;
mod target_framework;
mod using_change;
mod usings_table;

pub use properties_service::{ProjectPropertiesService, register_project_properties};
