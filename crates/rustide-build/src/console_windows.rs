//! The [`ConsoleWindows`] type and [`use_console_windows`].

use std::sync::Arc;

use gpui::{App, Global};
use rustide_debug_console::ConsoleWindowOpener;

use crate::build_options::ConsoleOpener;

/// What opens the console windows of debugged programs in an application. Until the application says so there is nothing, so that no test opens a window by
/// itself.
pub(crate) struct ConsoleWindows(ConsoleOpener);

impl Global for ConsoleWindows {}

impl ConsoleWindows {
    /// Returns what opens the windows of `app`, once [`use_console_windows`] has said so.
    pub(crate) fn of(app: &App) -> Option<ConsoleOpener> {
        app.try_global::<Self>().map(|windows| Arc::clone(&windows.0))
    }
}

/// Lets console programs that are debugged in `app` have windows, which `opener` opens (DEBUGRUN-140). Only the executables of Rustide call this, once and
/// before the feature is registered; without it these programs run as DEBUGRUN-006 says.
pub fn use_console_windows(app: &mut App, opener: ConsoleWindowOpener) {
    app.set_global(ConsoleWindows(Arc::new(move |title| opener.open(title))));
}
