//! What every window of Rustide tells the desktop about the program that it belongs to (MAINWIN-050).

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, AppContext as _, Global, Task, Window, WindowOptions};
use image::RgbaImage;

/// What the windows call the program. Under Wayland a desktop finds the entry of the application menu by it, with the icon, and a window without a name cannot
/// come forward by itself.
const PROGRAM_NAME: &str = "rustide";

/// What a window calls the program for the moment in which it takes its name again.
const PASSING_NAME: &str = "rustide-renewed";

/// The program icon that the windows bring, seen from the assets folder.
const ICON_FILE: &str = "icons/application/rustide-256.png";

/// The program icon, for the windows that bring it with them. Without this global, or without an icon in it, they bring none.
#[derive(Debug, Clone, Default)]
pub struct ProgramIcon(pub Option<Arc<RgbaImage>>);

impl Global for ProgramIcon {}

impl ProgramIcon {
    /// Reads the icon in the folder `assets`. One that is missing or damaged is as if there were none. This blocks.
    pub fn read(assets: &Path) -> Self {
        let icon = image::open(assets.join(ICON_FILE)).inspect_err(|error| tracing::debug!(%error, "the windows bring no icon")).ok();
        Self(icon.map(|opened| Arc::new(opened.into_rgba8())))
    }

    /// Reads the icon in the folder `assets` in the background for the windows that open once the returned task has ended.
    pub fn load(app: &App, assets: PathBuf) -> Task<()> {
        let reading = app.background_spawn(async move { Self::read(&assets) });
        app.spawn(async move |task_app| {
            let icon = reading.await;
            task_app.update(|icon_app| icon_app.set_global(icon));
        })
    }
}

/// Returns the options that every window of Rustide starts from: gpui's own, with the name of the program and its icon.
pub fn program_window_options(app: &App) -> WindowOptions {
    let icon = app.try_global::<ProgramIcon>().and_then(|icon| icon.0.clone());
    WindowOptions { app_id: Some(PROGRAM_NAME.to_owned()), icon, ..WindowOptions::default() }
}

/// Lets `window` tell the desktop its name anew, so that this looks for the entry of the program again. It takes another name first, because a desktop may
/// ignore a name that a window has already.
pub(crate) fn renew_program_name(window: &mut Window) {
    window.set_app_id(PASSING_NAME);
    window.set_app_id(PROGRAM_NAME);
}
