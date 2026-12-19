//! Find in Files: searching the text of many files at once, and the list of what was found.

mod active_search;
mod active_step;
mod earlier_texts;
mod edited_files;
mod expression_check;
mod file_text;
mod file_to_search;
mod files_to_search;
mod find_commands;
mod find_in_files;
mod find_step;
mod folder_walk;
mod line_cursor;
mod look_in;
mod matching_lines;
mod path_key;
mod places_to_look_in;
mod result_list;
mod search_access;
mod search_choices;
mod search_place;
mod search_progress;
mod search_result;
mod search_run;
mod searched_file;
mod solution_limit;
mod text_pattern;
mod text_query;

pub use find_in_files::FindInFiles;
