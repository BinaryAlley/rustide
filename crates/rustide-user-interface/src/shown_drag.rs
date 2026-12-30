//! The [`ShownDrag`] type: what a person sees while a tool window is dragged (DOCK-076).

use gpui::{Bounds, Pixels};
use serde_json::{Value, json};

use crate::{DockTarget, ToolWindowId, dock_overlay::DropPreview, share_number};

/// What a person sees while tool windows are dragged, for automation.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ShownDrag {
    /// The windows that are dragged, in the order of their tabs.
    pub(crate) windows: Vec<ToolWindowId>,
    /// Where they would go if they were let go now, if that is on a target.
    pub(crate) target: Option<DockTarget>,
    /// The drop preview, if one shows.
    pub(crate) preview: Option<DropPreview>,
}

impl ShownDrag {
    /// Returns the drag as automation shows it.
    pub(crate) fn to_json(&self) -> Value {
        let preview = self.preview.map(|preview| match preview {
            DropPreview::Area(area) => json!({ "page": area_json(area), "tab": null }),
            DropPreview::PageWithTab(shape) => json!({ "page": area_json(shape.page), "tab": area_json(shape.tab) }),
        });
        json!({
            "toolWindows": self.windows.iter().map(|id| id.as_str()).collect::<Vec<_>>(),
            "target": self.target.map(|target| target.to_string()),
            "preview": preview,
        })
    }
}

/// Returns `area` as automation shows it.
fn area_json(area: Bounds<Pixels>) -> Value {
    let number = |length: Pixels| share_number(f32::from(length));
    json!({ "x": number(area.left()), "y": number(area.top()), "width": number(area.size.width), "height": number(area.size.height) })
}

#[cfg(test)]
#[path = "../tests/unit/shown_drag.rs"]
mod tests;
