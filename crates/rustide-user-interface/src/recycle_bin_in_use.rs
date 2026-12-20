//! The [`RecycleBinInUse`] type.

use gpui::{App, Global};
use rustide_platform::RecycleBin;

/// The recycle bin that everything in this application goes to. It is the one of the operating system unless another one was set, as tests do.
#[derive(Debug, Clone)]
pub struct RecycleBinInUse(RecycleBin);

impl Global for RecycleBinInUse {}

impl RecycleBinInUse {
    /// Lets everything go to `bin` from now on.
    pub fn set(app: &mut App, bin: RecycleBin) {
        app.set_global(Self(bin));
    }

    /// Returns the recycle bin. Asking it or giving something to it blocks, so that belongs on a background thread.
    pub fn of(app: &App) -> RecycleBin {
        app.try_global::<Self>().map_or_else(RecycleBin::of_the_system, |in_use| in_use.0.clone())
    }
}
