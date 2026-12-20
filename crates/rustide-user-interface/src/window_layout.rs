//! The [`WindowLayout`] type.

use std::{path::PathBuf, rc::Rc, time::Duration};

use gpui::{App, AppContext as _, Entity, Global, Task};
use rustide_workspace::WindowLayoutFile;

use crate::{DockingService, ExitWork, register_exit_work, window_layout_store::WindowLayoutStore};

/// How long Rustide waits for the file when it exits (EXITING-011).
const WRITING_PATIENCE: Duration = Duration::from_secs(10);

/// Where the windows are, kept from one run to the next in a file of its own (DOCK-035, DOCK-049 to DOCK-054, ADR 0008).
///
/// Only a Rustide with a window keeps it. The application calls [`Self::start`] as early as it can, [`Self::follow`] once the features have registered their
/// tool windows, and opens its window when [`Self::loaded`] has ended. Features do nothing for it: the place of a tool window is kept under its
/// [`crate::ToolWindowId`], which therefore never changes.
#[derive(Debug)]
pub struct WindowLayout {
    /// What is kept, and what the file does not have yet.
    store: Entity<WindowLayoutStore>,
}

impl Global for WindowLayout {}

impl WindowLayout {
    /// Begins to read the file in `folder` in the background. Without a folder, every run starts with the default layout, as it does when this is never called.
    /// The folder is that of the settings, which is closed to AI agents ([`crate::SettingsRegistry::start`]).
    pub fn start(app: &mut App, folder: Option<PathBuf>) {
        let Some(folder) = folder else {
            tracing::warn!("no folder for the user's configuration is known, so the window layout is not kept");
            return;
        };
        let store = app.new(|context| WindowLayoutStore::new(WindowLayoutFile::new(folder), context));
        let finishing = store.clone();
        let finish = Rc::new(move |finish_app: &mut App| finishing.update(finish_app, WindowLayoutStore::finish));
        if let Err(error) = register_exit_work(app, ExitWork { name: "Window layout", limit: WRITING_PATIENCE, finish }) {
            tracing::error!(%error, "Rustide does not wait for the window layout when it exits");
        }
        app.set_global(Self { store });
    }

    /// Puts the tool windows of `docking` where they were when Rustide ran last, as soon as the file was read, and from then on keeps where they are. What the
    /// user changes before that counts more than what is in the file.
    pub fn follow(app: &mut App, docking: &Entity<DockingService>) {
        if let Some(store) = Self::store(app) {
            store.update(app, |layout, context| layout.follow(docking, context));
        }
    }

    /// Returns a task that ends when the stored layout is in force. After half a second it ends without that, and the stored layout waits for the next start
    /// (DOCK-054).
    pub fn loaded(app: &mut App) -> Task<()> {
        Self::store(app).map_or_else(|| Task::ready(()), |store| store.update(app, WindowLayoutStore::loaded))
    }

    /// Returns what keeps the layout, if anything does.
    fn store(app: &App) -> Option<Entity<WindowLayoutStore>> {
        app.try_global::<Self>().map(|layout| layout.store.clone())
    }
}
