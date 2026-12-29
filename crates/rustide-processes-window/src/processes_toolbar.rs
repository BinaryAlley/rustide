//! The toolbar of the window (PROCESSES-002).

use rustide_user_interface::{ToolbarButton, ToolbarItem};

use crate::window_commands::{ATTACH, DETACH, TERMINATE};

/// Returns the controls, left to right as in the observation.
pub(crate) fn toolbar_items() -> Vec<ToolbarItem> {
    vec![
        ToolbarItem::Button(ToolbarButton::new(DETACH, "detach-all", "Detach Process")),
        ToolbarItem::Button(ToolbarButton::new(TERMINATE, "terminate-process", "Terminate Process")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(ATTACH, "attach-to-process", "Attach to Process")),
    ]
}
