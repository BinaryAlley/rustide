//! The [`FileDragKeys`] type.

use std::{fmt, rc::Rc};

use gpui::{App, Global, Modifiers};
use rustide_platform::HeldKeys;

/// Tells which keys are held, or `None` when the system does not say so.
type KeyReader = Rc<dyn Fn() -> Option<HeldKeys>>;

/// How this application learns which keys are held while another program lets files be dragged over it (FILEOP-153). The keys go to that program then, and the
/// events of the drag do not have them.
///
/// Only the real application hands in a reader of the system's keys. Without one, no key counts but those that the events have.
#[derive(Default)]
pub struct FileDragKeys(Option<KeyReader>);

impl fmt::Debug for FileDragKeys {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("FileDragKeys").field("is_handed_in", &self.0.is_some()).finish()
    }
}

impl Global for FileDragKeys {}

impl FileDragKeys {
    /// Lets `reader` say which keys are held from now on.
    pub fn use_reader(app: &mut App, reader: impl Fn() -> Option<HeldKeys> + 'static) {
        app.set_global(Self(Some(Rc::new(reader))));
    }

    /// Returns the keys that are held now, which are `told` when nobody else knows.
    pub(crate) fn held(app: &App, told: Modifiers) -> Modifiers {
        let Some(held) = app.try_global::<Self>().and_then(|keys| keys.0.as_ref()?()) else { return told };
        let command = if held.is_command_held { Modifiers::secondary_key(app) } else { Modifiers::none() };
        Modifiers { shift: held.is_shift_held, ..command }
    }
}

#[cfg(test)]
#[path = "../tests/unit/file_drag_keys.rs"]
mod tests;
