//! Operating system calls that differ between Windows, Linux and macOS.

mod background_process;
mod break_key;
mod caret_blink;
mod choice_outcome;
#[cfg(windows)]
mod component_use;
mod computer_of_path;
mod configuration_folder;
mod error;
mod file_version;
mod folder_change_reporter;
mod folder_depth;
mod folder_watch;
mod folder_watch_event;
mod folder_watch_events;
mod followed_folder;
mod hidden_folder;
mod letter_case;
mod marked_name;
mod monitor_scale_factor;
mod native_window;
mod path_destination;
mod path_from_bytes;
mod path_set;
mod path_spelling;
mod process_tree;
mod recycle_bin;
mod recycle_bin_error;
mod save_note;
mod save_recovery;
mod saved_version;
mod saves_folder;
mod system_watcher;
mod taskbar_button_watch;
#[cfg(windows)]
mod taskbar_list;
mod taskbar_progress;
mod temporary_file;
mod title_bar_height;
mod two_versions;
mod unfinished_save;
mod waiting_changes;
mod whole_file;
mod window_move;
mod window_move_watch;

#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;

pub use background_process::hide_console_window;
pub use break_key::break_key_name;
pub use caret_blink::caret_blink_interval;
pub use choice_outcome::ChoiceOutcome;
pub use computer_of_path::is_on_another_computer;
pub use configuration_folder::configuration_folder;
pub use error::FolderWatchError;
pub use file_version::FileVersion;
pub use folder_change_reporter::FolderChangeReporter;
pub use folder_depth::FolderDepth;
pub use folder_watch::FolderWatch;
pub use folder_watch_event::FolderWatchEvent;
pub use folder_watch_events::FolderWatchEvents;
pub use hidden_folder::{hide_folder, is_hidden_folder};
pub use letter_case::ignores_letter_case;
pub use monitor_scale_factor::monitor_scale_factor;
pub use native_window::NativeWindow;
pub use path_destination::{DISKS_USUALLY_IGNORE_CASE, PathDestination, is_in_rustide_folder, normalize_lexically, part_key};
pub use path_from_bytes::path_from_bytes;
pub use path_set::PathSet;
pub use path_spelling::{is_same_path, plain_path, plain_path_on_disk, small_letter};
pub use process_tree::{ProcessStreams, ProcessTree};
pub use recycle_bin::RecycleBin;
pub use recycle_bin_error::RecycleBinError;
pub use save_recovery::SaveRecovery;
pub use saved_version::SavedVersion;
pub use saves_folder::SavesFolder;
pub use taskbar_button_watch::TaskbarButtonWatch;
pub use taskbar_progress::TaskbarProgress;
pub use temporary_file::is_temporary_file;
pub use title_bar_height::title_bar_height;
pub use two_versions::TwoVersions;
pub use unfinished_save::UnfinishedSave;
pub use whole_file::{replace_whole_file, write_whole_file, write_whole_file_through};
pub use window_move::{PointerState, WindowMove};
pub use window_move_watch::WindowMoveWatch;
