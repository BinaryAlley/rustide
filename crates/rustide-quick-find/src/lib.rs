//! Quick Find: the small box over the editor that marks every match in the open document and goes from one to the next.

mod box_choice;
mod box_control;
mod box_look;
mod box_place;
mod document_area;
mod document_replacement;
mod document_search;
mod file_operation;
mod find_box;
mod find_box_expressions;
mod find_box_lists;
mod find_box_parts;
mod find_commands;
mod found;
mod incremental_commands;
mod incremental_search;
mod joined_layout;
mod last_step;
mod match_search;
mod ongoing_work;
mod open_box;
mod quick_find;
mod quick_find_settings;
mod running_search;
mod search_step;
mod searched_area;
mod searched_text;
mod wider_search;

pub use quick_find::{register_quick_find, register_quick_find_options};
