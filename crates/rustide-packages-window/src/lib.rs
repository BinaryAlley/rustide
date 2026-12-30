//! The NuGet window (specs/packages/nuget-window.md): a document for each project that lists its packages, finds new ones in the package sources and shows what
//! is known about them. [`register_packages_window`] adds it to the application.
//!
//! A [`PackagesOptions`] says how the host for packages is started, one process that all windows share. What an agent may have of it goes by
//! [`ASK_PACKAGE_SOURCES`].

mod bounded_work;
mod central_versions;
mod change_planning;
mod change_report;
mod harmless_text;
mod inline_markdown;
mod installed_packages;
mod license_question;
mod markdown;
mod nuget_file_writer;
mod package_answers;
mod package_change_run;
mod package_change_work;
mod package_details_view;
mod package_host;
mod package_list_view;
mod package_news;
mod package_page;
mod package_pictures;
mod package_question;
mod package_rows;
mod package_search;
mod package_selection;
mod package_text_view;
mod package_trouble;
mod package_version_number;
mod packages_commands;
mod packages_document;
mod packages_options;
mod packages_permission;
mod packages_service;
mod packages_states;
mod packages_view_commands;
mod packages_window;
mod picture_content;
mod planned_change;
mod planned_changes;
mod possible_changes;
mod preview_question;
mod project_file_writer;
mod project_table_view;
mod row_places;
mod shown_pictures;
mod shown_row;
mod solution_change;
mod solution_listing;
mod solution_packages;
mod source_commands;
mod source_draft;
mod source_pages;
mod source_settings;
mod view_parts;
mod wanted_change;

pub use packages_options::PackagesOptions;
pub use packages_permission::ASK_PACKAGE_SOURCES;
pub use packages_service::{PackagesService, register_packages_window};
