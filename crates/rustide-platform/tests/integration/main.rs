//! Integration tests for the public API of `rustide-platform`.

mod background_process;
mod break_key;
mod caret_blink;
mod chosen_version;
mod computer_of_path;
mod configuration_folder;
mod connect_to_runtime;
mod console_window;
mod desktop_entry;
mod file_bytes;
mod file_rename;
mod folder_watch;
mod free_memory;
mod free_space;
mod held_folder;
mod hidden_folder;
mod local_connection;
mod local_listener;
mod local_state_folder;
#[cfg(windows)]
mod named_files;
mod new_file_bytes;
#[cfg(windows)]
mod own_console;
#[cfg(windows)]
mod pipe_rights;
mod private_file;
mod private_folder;
mod process_ending;
mod process_meter;
mod process_tree;
mod recycle_bin;
mod rich_clipboard;
mod runtime_programs;
mod system_code_page;
mod taskbar_progress;
mod unfinished_saves;
mod watched_folders;
