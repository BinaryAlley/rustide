//! The Rustide desktop app. Pass a solution file's path to open it at start.
//!
//! While it runs and the user has MCP on, an agent can attach to it with `rustide-cli mcp --attach`: it listens for automation on the
//! loopback interface and publishes where in [`AutomationEndpoint::default_file`].
//!
//! On Windows it is a windowed program, so starting it opens no console window (MAINWIN-038); other platforms ignore
//! the attribute below.

#![windows_subsystem = "windows"]

use std::{env, path::PathBuf, sync::Arc};

use gpui::App;
use rustide::{assets_folder, main_window_bounds, start_desktop_or_exit, use_real_console_windows};
use rustide_automation::AutomationEndpoint;
use rustide_containers_window::{ContainerEngineClient, EngineLimits, use_container_engine_clients};
use rustide_editor_view::{SystemRichClipboard, use_rich_clipboard};
use rustide_git::GitServiceOptions;
use rustide_platform::{DesktopEntry, RecycleBin, configuration_folder, held_keys, local_state_folder};
use rustide_user_interface::{
    AssetFolderSource, FileClipboardInUse, FileDragKeys, FolderPrograms, RecentSolutions, RecycleBinInUse, SettingsRegistry, SolutionState,
    SystemFileClipboard, SystemFolderOpener, SystemWebPageOpener, WebPages, WindowLayout, keep_application_menu_entry,
};

fn main() {
    let solution_path = env::args_os().nth(1).map(PathBuf::from);
    gpui_platform::application().with_assets(AssetFolderSource::new(assets_folder())).run(move |app: &mut App| {
        SettingsRegistry::start(app, configuration_folder());
        WindowLayout::start(app, configuration_folder());
        RecentSolutions::start(app, configuration_folder());
        SolutionState::start(app, local_state_folder());
        let bounds = main_window_bounds(app, true);
        let git_options = GitServiceOptions::for_installed_git(configuration_folder());
        use_container_engine_clients(app, ContainerEngineClient::from_environment(), EngineLimits::default());
        use_real_console_windows(app);
        use_rich_clipboard(app, Arc::new(SystemRichClipboard));
        WebPages::use_opener(app, Arc::new(SystemWebPageOpener));
        FolderPrograms::use_opener(app, Arc::new(SystemFolderOpener));
        RecycleBinInUse::set(app, RecycleBin::of_the_system());
        FileClipboardInUse::set(app, Arc::new(SystemFileClipboard));
        FileDragKeys::use_reader(app, held_keys);
        start_desktop_or_exit(app, solution_path, &AutomationEndpoint::default_file(), bounds, git_options);
        keep_application_menu_entry(app, DesktopEntry::of_this_program(&assets_folder()));
    });
}
