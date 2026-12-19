//! The Rustide desktop app. Pass a solution file's path to open it at start.
//!
//! While it runs, an agent can attach to it with `rustide-cli mcp --attach`: it listens for automation on the
//! loopback interface and publishes where in [`AutomationEndpoint::default_file`].
//!
//! On Windows it is a windowed program, so starting it opens no console window (MAINWIN-038); other platforms ignore
//! the attribute below.

#![windows_subsystem = "windows"]

use std::{env, path::PathBuf, sync::Arc};

use gpui::App;
use rustide::{assets_folder, main_window_bounds, start_desktop};
use rustide_automation::AutomationEndpoint;
use rustide_git::{GitProgram, GitServiceOptions};
use rustide_platform::configuration_folder;
use rustide_user_interface::{AssetFolderSource, SettingsRegistry};

fn main() {
    let solution_path = env::args_os().nth(1).map(PathBuf::from);
    gpui_platform::application().with_assets(AssetFolderSource::new(assets_folder())).run(move |app: &mut App| {
        SettingsRegistry::start(app, configuration_folder());
        let bounds = main_window_bounds(app, true);
        let git_options = GitServiceOptions::new(Arc::new(GitProgram::from_environment()));
        match start_desktop(app, solution_path, &AutomationEndpoint::default_file(), bounds, git_options) {
            Ok(_) => app.activate(true),
            Err(error) => {
                tracing::error!(%error, "Rustide could not start");
                app.quit();
            }
        }
    });
}
