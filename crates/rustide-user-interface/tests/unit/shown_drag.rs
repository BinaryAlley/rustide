//! Unit tests for [`ShownDrag`].

use gpui::{Bounds, Pixels, point, px, size};
use serde_json::{Value, json};

use crate::{DockSide, DockTarget, GroupId, PageWithTab, ToolWindowId, dock_overlay::DropPreview, shown_drag::ShownDrag};

/// A window that is dragged.
const EXPLORER: ToolWindowId = ToolWindowId::new("explorer");

/// Another one, which is a tab behind it.
const OUTPUT: ToolWindowId = ToolWindowId::new("output");

/// Returns an area of `width` and `height` at `x` and `y`.
fn area(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
}

/// Covers DOCK-076: automation reads the target as the command takes it, and the areas that show, with `null` for what does not.
#[test]
fn to_json_when_the_preview_differs_should_give_the_target_and_the_areas_that_show() {
    // Arrange
    let windows = vec![EXPLORER, OUTPUT];
    let shape = PageWithTab { page: area(700.0, 50.0, 300.0, 480.0), tab: area(780.5, 530.0, 60.0, 20.0), tab_side: DockSide::Bottom };
    let place = DockTarget::Tab { group: GroupId(3), place: 1 };
    let page = json!({ "x": 700.0, "y": 50.0, "width": 300.0, "height": 480.0 });
    let tab = json!({ "x": 780.5, "y": 530.0, "width": 60.0, "height": 20.0 });
    let cases = [
        (None, None, Value::Null, Value::Null),
        (Some(place), Some(DropPreview::PageWithTab(shape)), json!("group:3:tab:1"), json!({ "page": page, "tab": tab })),
        (Some(DockTarget::MainWindowEdge(DockSide::Right)), Some(DropPreview::Area(shape.page)), json!("edge:right"), json!({ "page": page, "tab": null })),
    ];

    for (target, preview, expected_target, expected_preview) in cases {
        // Act
        let shown = ShownDrag { windows: windows.clone(), target, preview }.to_json();

        // Assert
        assert_eq!(shown, json!({ "toolWindows": ["explorer", "output"], "target": expected_target, "preview": expected_preview }));
    }
}
