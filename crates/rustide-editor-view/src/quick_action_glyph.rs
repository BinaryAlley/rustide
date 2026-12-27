//! The glyph of the quick actions in the margin of the caret's line (QUICKACT-001 to QUICKACT-004).

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div,
    px,
};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{TooltipView, icon_of_size, to_color};

use crate::{EditorView, editor_geometry::EditorGeometry, editor_painter::EditorPaint};

/// The tooltip of the glyph.
const TOOLTIP: &str = "Quick Actions (Alt+Enter or Ctrl+.)";

/// Where the glyph is beside a line, in logical pixels from the left of the text area and the top of the line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GlyphPlace {
    /// The left edge of its frame.
    pub(crate) left: f32,
    /// The top edge of its frame.
    pub(crate) top: f32,
    /// The width of the frame with the arrow.
    pub(crate) framed_width: f32,
    /// The height of the frame, and its width without the arrow.
    pub(crate) side: f32,
}

impl GlyphPlace {
    /// Returns the place in an editor with `geometry`: over the change marks and the outlining, which it takes no room from.
    pub(crate) fn new(geometry: &EditorGeometry, theme: &Theme) -> Self {
        let metrics = &theme.metrics;
        let side = metrics.editor_quick_action_box_height.get() * geometry.scale;
        let center = geometry.outlining_center - metrics.editor_quick_action_distance.get() * geometry.scale;
        Self {
            left: (center - side / 2.0).max(0.0),
            top: (geometry.line_height - side) / 2.0,
            framed_width: metrics.editor_quick_action_box_width.get() * geometry.scale,
            side,
        }
    }
}

impl EditorView {
    /// Returns the glyph on the caret's line, over the text canvas, when something is offered there and the line is in view.
    pub(crate) fn render_quick_action_glyph(&self, paint: &EditorPaint, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Option<AnyElement> {
        if !paint.is_pane_with_focus {
            return None;
        }
        let (line, glyph) = self.quick_action_glyph()?;
        let row = paint.frame.rows.iter().find(|row| row.number.checked_sub(1) == Some(line.get()))?;
        let place = GlyphPlace::new(&paint.geometry, theme);
        let is_framed = self.quick_actions.is_glyph_pointed || self.quick_actions.menu.is_some();
        let icon_side = LogicalPixels::new(theme.metrics.icon_size.get() * paint.geometry.scale);
        let picture = div().flex_none().w(px(place.side)).flex().justify_center().child(icon_of_size(glyph.icon(), icon_side, window));
        let mut element = div()
            .id("editor-quick-actions-glyph")
            .debug_selector(|| "editor-quick-actions-glyph".to_owned())
            .absolute()
            .left(px(place.left))
            .top(px(row.top + place.top))
            .w(px(if is_framed { place.framed_width } else { place.side }))
            .h(px(place.side))
            .flex()
            .items_center()
            .overflow_hidden()
            .cursor_default()
            .tooltip(TooltipView::builder(TOOLTIP))
            .on_hover(context.listener(|this, is_pointed: &bool, _, hover_context| {
                this.quick_actions.is_glyph_pointed = *is_pointed;
                hover_context.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                context.listener(|this, _, press_window, press_context| this.click_quick_action_glyph(press_window, press_context)),
            )
            .child(picture);
        if is_framed {
            let arrow_room = place.framed_width - place.side;
            let frame = div()
                .absolute()
                .inset_0()
                .border(px(theme.metrics.editor_quick_action_border.get() * paint.geometry.scale))
                .border_color(to_color(theme.colors.quick_action_border));
            let arrow = div().flex_none().w(px(arrow_room)).flex().justify_center().overflow_hidden().child(icon_of_size("dropdown-arrow", icon_side, window));
            element = element.bg(to_color(theme.colors.menu_fill)).child(arrow).child(frame);
        }
        Some(element.into_any_element())
    }
}
