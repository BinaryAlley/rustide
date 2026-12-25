//! The parts of Rustide that the desktop app and the headless command-line app share: setting up the services and
//! registering every built-in feature, the same way an outside extension registers (AGENTS.md rule 57).

mod agent_access;
mod announced_options;
mod taskbar_connection;
mod workbench;

pub use workbench::{Workbench, assets_folder, main_window_bounds, open_main_window, start_desktop, start_desktop_or_exit, use_real_console_windows};
