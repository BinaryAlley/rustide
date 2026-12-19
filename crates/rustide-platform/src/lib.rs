//! Operating system calls that differ between Windows, Linux and macOS.

mod background_process;
mod break_key;
mod caret_blink;
mod configuration_folder;
mod error;
mod folder_change_reporter;
mod folder_depth;
mod folder_watch;
mod folder_watch_event;
mod folder_watch_events;
mod followed_folder;
mod native_window;
mod path_destination;
mod path_from_bytes;
mod path_spelling;
mod process_tree;
mod system_watcher;
mod waiting_changes;

pub use background_process::hide_console_window;
pub use break_key::break_key_name;
pub use caret_blink::caret_blink_interval;
pub use configuration_folder::configuration_folder;
pub use error::FolderWatchError;
pub use folder_change_reporter::FolderChangeReporter;
pub use folder_depth::FolderDepth;
pub use folder_watch::FolderWatch;
pub use folder_watch_event::FolderWatchEvent;
pub use folder_watch_events::FolderWatchEvents;
pub use native_window::NativeWindow;
pub use path_destination::{PathDestination, normalize_lexically};
pub use path_from_bytes::path_from_bytes;
pub use path_spelling::{is_same_path, plain_path, plain_path_on_disk};
pub use process_tree::{ProcessStreams, ProcessTree};
