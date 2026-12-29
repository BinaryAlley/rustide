//! The [`OverflowingToolbar`] type.

use std::panic;

use gpui::{
    Anchor, AnyElement, App, AvailableSpace, Bounds, ContentMask, Div, Element, ElementId, Entity, GlobalElementId, InspectorElementId,
    InteractiveElement as _, IntoElement, KeyDownEvent, LayoutId, MouseButton, ParentElement as _, Pixels, Style, Styled as _, Window, anchored, deferred, div,
    point, px, relative, size,
};
use rustide_theme::ThemeMetrics;

use crate::{
    ActiveTheme, ToolbarButton, ToolbarItem, ToolbarOverflow, ToolbarSearchBox, popup_backdrop, popup_panel, to_pixels,
    toolbar_fit::{BoxWidth, EntryWidth, ToolbarFit},
};

/// The room of an element that is as large as what is in it.
const AS_LARGE_AS_NEEDED: gpui::Size<AvailableSpace> = gpui::Size { width: AvailableSpace::MaxContent, height: AvailableSpace::MaxContent };

/// The toolbar of a tool window in which nothing is cut off (SETOOL-022).
///
/// What does not fit is left out from the right. A mark at the right end then runs the command that opens a bar with it, where everything looks and works as
/// in the toolbar. What fits is worked out from the widths measured in the same frame, so no frame shows too much.
#[derive(Debug)]
pub struct OverflowingToolbar {
    /// The entries, left to right.
    items: Vec<ToolbarItem>,
    /// What did not fit, and whether the bar is open.
    overflow: Entity<ToolbarOverflow>,
}

/// Returns the toolbar of a tool window with `items` from left to right, which leaves out what does not fit and says so in `overflow`. A search box at the end
/// gets narrower first, and is left out last.
pub const fn overflowing_toolbar(items: Vec<ToolbarItem>, overflow: Entity<ToolbarOverflow>) -> OverflowingToolbar {
    OverflowingToolbar { items, overflow }
}

impl OverflowingToolbar {
    /// Returns the search box at the end, if there is one.
    fn search_box(&self) -> Option<ToolbarSearchBox> {
        match self.items.last() {
            Some(ToolbarItem::SearchBox(search_box)) => Some(search_box.clone()),
            Some(ToolbarItem::Button(_) | ToolbarItem::DropDownBox(_) | ToolbarItem::Control(_) | ToolbarItem::Separator) | None => None,
        }
    }

    /// Returns what `fit` leaves out of the first `entry_count` entries and of the search box after them. It does not begin with a separator.
    fn left_out(&self, entry_count: usize, fit: &ToolbarFit) -> Vec<ToolbarItem> {
        let entries = self.items.iter().take(entry_count).skip(fit.shown_count);
        let search_box = self.items.iter().skip(entry_count).filter(|_| fit.box_width.is_none());
        entries.chain(search_box).skip_while(|item| matches!(item, ToolbarItem::Separator)).cloned().collect()
    }

    /// Returns the button at the right end that opens the bar with `left_out`. It is marked as not implemented while something in the bar is, because what is
    /// not implemented has to be visible without opening anything (AGENTS.md rule 30).
    fn mark(&self, left_out: &[ToolbarItem], app: &App) -> ToolbarButton {
        let overflow = self.overflow.read(app);
        let button = ToolbarButton::new(overflow.open_command, "toolbar-overflow", "More buttons")
            .drop_down_open(overflow.is_open)
            .hiding_not_implemented(left_out.iter().any(|item| !item.is_implemented(app)));
        if self.items.iter().any(ToolbarItem::is_row_height) { button.with_row_height() } else { button }
    }

    /// Returns the open bar with `left_out` in one row, whose top right corner is at the lower right corner of `toolbar`, over what closes it when the mouse is
    /// pressed elsewhere.
    fn bar(&self, left_out: &[ToolbarItem], toolbar: Bounds<Pixels>, window: &Window, app: &App) -> AnyElement {
        let theme = ActiveTheme::of(app);
        let overflow = self.overflow.read(app);
        let open_command = overflow.open_command;
        let (pressed_beside, escaped) = (self.overflow.clone(), self.overflow.clone());
        let backdrop = popup_backdrop(window, move |_, _, press_app| ToolbarOverflow::run_close(&pressed_beside, press_app));
        let height = to_pixels(theme.metrics.tool_window_toolbar_height);
        let mut panel = popup_panel(&theme)
            .debug_selector(move || format!("{open_command}-bar"))
            .occlude()
            .flex()
            .flex_row()
            .items_center()
            .h(height)
            .px(to_pixels(theme.metrics.tool_window_toolbar_inset))
            .on_key_down(move |event: &KeyDownEvent, _, key_app| {
                if event.keystroke.key == "escape" {
                    ToolbarOverflow::run_close(&escaped, key_app);
                    key_app.stop_propagation();
                }
            })
            .children(left_out.iter().map(|item| self.bar_cell(item, app)));
        if let Some(focus) = &overflow.focus {
            panel = panel.track_focus(focus.handle());
        }
        // It has the priority of its backdrop, so that the backdrop of a list opened from it, which comes later, covers it as well.
        let placed = deferred(anchored().anchor(Anchor::TopRight).position(toolbar.bottom_right()).snap_to_window().child(panel)).with_priority(1);
        div().child(backdrop).child(placed).into_any_element()
    }

    /// Returns `item` as it stands in the bar, which hears of a click on it unless it is disabled.
    fn bar_cell(&self, item: &ToolbarItem, app: &App) -> Div {
        let cell = div().flex().flex_none().items_center().child(item.clone());
        let Some(command) = item.command().filter(|_| item.is_enabled(app)) else { return cell };
        let (pressed, released) = (self.overflow.clone(), self.overflow.clone());
        // These hear of the mouse before the control does, which may keep a press to itself.
        cell.capture_any_mouse_down(move |event, _, press_app| {
            if event.button == MouseButton::Left {
                pressed.update(press_app, |overflow, _| overflow.press(command));
            }
        })
        .capture_any_mouse_up(move |event, _, release_app| {
            if event.button == MouseButton::Left {
                released.update(release_app, |overflow, context| overflow.release(command, context));
            }
        })
    }

    /// Follows what is left out in this frame: closes the bar when it has done its work or nothing is left out any more, and takes the focus along. Returns
    /// whether the bar is drawn.
    fn follow(&self, left_out: &[ToolbarItem], window: &mut Window, app: &mut App) -> bool {
        let has_open_list = left_out.iter().any(ToolbarItem::is_list_open);
        let commands = left_out.iter().filter_map(ToolbarItem::command).collect();
        let (is_open, is_done) = self.overflow.update(app, |overflow, context| {
            overflow.set_left_out(commands);
            overflow.follow_focus(window, context);
            (overflow.is_open, overflow.is_open && overflow.follow_use(has_open_list))
        });
        if is_done {
            let overflow = self.overflow.clone();
            window.defer(app, move |_, close_app| ToolbarOverflow::run_close(&overflow, close_app));
        }
        is_open
    }
}

/// Returns `item` laid out in a cell as high as the toolbar and as wide as the item with the space around it, and that width.
fn laid_out_cell(item: impl IntoElement, metrics: &ThemeMetrics, window: &mut Window, app: &mut App) -> (AnyElement, Pixels) {
    let height = to_pixels(metrics.tool_window_toolbar_height);
    let mut cell = div().flex().flex_none().items_center().h(height).child(item).into_any_element();
    let width = cell.layout_as_root(AS_LARGE_AS_NEEDED, window, app).width;
    (cell, width)
}

/// Returns the entry `item` laid out, and how wide it is.
fn measured_cell(item: &ToolbarItem, metrics: &ThemeMetrics, window: &mut Window, app: &mut App) -> (AnyElement, EntryWidth) {
    let (cell, width) = laid_out_cell(item.clone(), metrics, window, app);
    (cell, EntryWidth { width, is_separator: item.command().is_none() })
}

impl Element for OverflowingToolbar {
    /// What is drawn.
    type PrepaintState = Vec<AnyElement>;
    type RequestLayoutState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        app: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let height = to_pixels(ActiveTheme::of(app).metrics.tool_window_toolbar_height);
        let style = Style { size: size(relative(1.0).into(), height.into()), flex_shrink: 0.0, ..Style::default() };
        (window.request_layout(style, [], app), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        app: &mut App,
    ) -> Self::PrepaintState {
        let metrics = ActiveTheme::of(app).metrics;
        let search_box = self.search_box();
        let entry_count = self.items.len() - usize::from(search_box.is_some());
        let entries: Vec<(AnyElement, EntryWidth)> = self.items.iter().take(entry_count).map(|item| measured_cell(item, &metrics, window, app)).collect();
        let widths: Vec<EntryWidth> = entries.iter().map(|(_, width)| *width).collect();
        let inset = to_pixels(metrics.tool_window_toolbar_inset);
        let mark_width = to_pixels(metrics.toolbar_button_width);
        let least = to_pixels(metrics.toolbar_search_box_minimum_width);
        let box_width = search_box.as_ref().map(|shown| BoxWidth { least, wanted: to_pixels(shown.width()) });
        let fit = ToolbarFit::new(&widths, box_width, mark_width, bounds.size.width - inset * 2.0);
        let left_out = self.left_out(entry_count, &fit);
        let is_bar_open = self.follow(&left_out, window, app);

        let mut places = Vec::with_capacity(self.items.len().saturating_add(1));
        let mut left = bounds.left() + inset;
        for (cell, entry) in entries.into_iter().take(fit.shown_count) {
            places.push((cell, left));
            left += entry.width;
        }
        let mut right = bounds.right() - inset;
        if fit.has_mark {
            right -= mark_width;
            places.push((laid_out_cell(self.mark(&left_out, app), &metrics, window, app).0, right));
            if !is_bar_open {
                // A list that a command opens meanwhile hangs from the mark, behind which its button is.
                let hidden_behind = Bounds::new(point(right, bounds.top()), size(mark_width, bounds.size.height));
                for item in &left_out {
                    item.record_bounds(hidden_behind);
                }
            }
        }
        if let (Some(shown), Some(width)) = (search_box, fit.box_width) {
            places.push((laid_out_cell(shown.resized(width), &metrics, window, app).0, right - width));
        }
        let mut drawn = Vec::with_capacity(places.len().saturating_add(1));
        window.with_content_mask(Some(ContentMask { bounds }), |masked| {
            for (mut cell, x) in places {
                cell.prepaint_at(point(x, bounds.top()), masked, app);
                drawn.push(cell);
            }
        });
        if is_bar_open {
            let mut bar = self.bar(&left_out, bounds, window, app);
            bar.prepaint_as_root(point(px(0.0), px(0.0)), AS_LARGE_AS_NEEDED, window, app);
            drawn.push(bar);
        }
        drawn
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _layout: &mut Self::RequestLayoutState,
        drawn: &mut Self::PrepaintState,
        window: &mut Window,
        app: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds }), |masked| {
            for element in drawn {
                element.paint(masked, app);
            }
        });
    }
}

#[cfg(test)]
#[path = "../tests/unit/overflowing_toolbar.rs"]
mod tests;
