//! The glyph of the quick actions in the margin of the caret's line (QUICKACT-001 to QUICKACT-004) and beside the box at the pointer (QUICKACT-005).

use std::rc::Rc;

use gpui::{
    AnyElement, AvailableSpace, Context, Div, InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _, Size, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, deferred, div, prelude::FluentBuilder as _, px,
};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{TooltipView, icon_of_size, to_color, to_pixels};

use crate::{EditorView, completion_popup::POPUP_PRIORITY, editor_geometry::EditorGeometry, editor_painter::EditorPaint, quick_actions::QuickActionGlyph};

/// The tooltip of the glyph.
const TOOLTIP: &str = "Quick Actions (Alt+Enter or Ctrl+.)";

/// Where the glyph is beside a line, in logical pixels from the left of the text area and the top of the line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GlyphPlace {
    /// The left edge of its frame.
    pub(crate) left: f32,
    /// The top edge of its frame.
    pub(crate) top: f32,
    /// The height of the frame, and its width without the arrow.
    pub(crate) side: f32,
}

impl GlyphPlace {
    /// Returns the place in an editor with `geometry`: over the change marks and the outlining, which it takes no room from.
    pub(crate) fn new(geometry: &EditorGeometry, theme: &Theme) -> Self {
        let metrics = &theme.metrics;
        let side = metrics.editor_quick_action_box_height.get() * geometry.scale;
        let center = geometry.outlining_center - metrics.editor_quick_action_distance.get() * geometry.scale;
        Self { left: (center - side / 2.0).max(0.0), top: (geometry.line_height - side) / 2.0, side }
    }
}

/// How a glyph is drawn, wherever it stands.
#[derive(Debug, Clone, Copy)]
struct GlyphLook {
    /// Which it is.
    glyph: QuickActionGlyph,
    /// Whether it has its frame and its arrow.
    is_framed: bool,
    /// Whether its menu is open, over which it shows no tooltip.
    is_menu_open: bool,
    /// How much larger than at a zoom of 100% it is.
    scale: f32,
    /// What finds it in a window.
    selector: &'static str,
}

impl EditorView {
    /// Returns the glyph on the caret's line, over the text canvas, when something is offered there and the line is in view.
    pub(crate) fn render_quick_action_glyph(&self, paint: &EditorPaint, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Option<AnyElement> {
        if !paint.is_pane_with_focus {
            return None;
        }
        let (line, glyph, is_menu_open) = self.quick_action_glyph()?;
        let row = paint.frame.rows.iter().find(|row| row.number.checked_sub(1) == Some(line.get()))?;
        let place = GlyphPlace::new(&paint.geometry, theme);
        let is_framed = self.quick_actions.is_glyph_pointed || is_menu_open;
        let look = GlyphLook { glyph, is_framed, is_menu_open, scale: paint.geometry.scale, selector: "editor-quick-actions-glyph" };
        let element = Self::glyph_element(look, theme, window, context).absolute().left(px(place.left)).top(px(row.top + place.top));
        let follow_pointer = context.listener(|this, is_pointed: &bool, _, hover_context| {
            this.quick_actions.is_glyph_pointed = *is_pointed;
            hover_context.notify();
        });
        Some(element.on_hover(follow_pointer).into_any_element())
    }

    /// Returns the glyph that stands beside the box at the pointer, without a place, when something can be fixed there (QUICKACT-005). It keeps the pointer
    /// from the text beneath it.
    pub(crate) fn render_glyph_at_pointer(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Option<AnyElement> {
        let (glyph, is_menu_open) = (self.quick_action_glyph_at_pointer()?, self.quick_actions.menu.is_some());
        let look = GlyphLook { glyph, is_framed: true, is_menu_open, scale: 1.0, selector: "editor-quick-actions-glyph-at-pointer" };
        Some(Self::glyph_element(look, theme, window, context).occlude().into_any_element())
    }

    /// Returns the glyph at the pointer while only its menu is open, where it stood beside the box (QUICKACT-005).
    pub(crate) fn render_glyph_of_menu_at_pointer(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Option<AnyElement> {
        if self.information.is_open() {
            return None;
        }
        let mut glyph = self.render_glyph_at_pointer(theme, window, context)?;
        let bounds = Rc::clone(&self.quick_actions.bounds_at_pointer).get()?;
        let placed = canvas(
            move |_, prepaint_window, prepaint_app| {
                glyph.layout_as_root(Size::new(AvailableSpace::MaxContent, AvailableSpace::MaxContent), prepaint_window, prepaint_app);
                glyph.prepaint_at(bounds.origin, prepaint_window, prepaint_app);
                glyph
            },
            |_, mut drawn, paint_window, paint_app| drawn.paint(paint_window, paint_app),
        );
        Some(deferred(placed.absolute().size_0()).with_priority(POPUP_PRIORITY).into_any_element())
    }

    /// Returns a glyph that looks as `look` says and opens the menu.
    fn glyph_element(look: GlyphLook, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Stateful<Div> {
        let GlyphLook { glyph, is_framed, is_menu_open, scale, selector } = look;
        let metrics = &theme.metrics;
        let (side, framed_width) = (to_pixels(metrics.editor_quick_action_box_height) * scale, to_pixels(metrics.editor_quick_action_box_width) * scale);
        let icon_side = LogicalPixels::new(metrics.icon_size.get() * scale);
        let picture = div().flex_none().w(side).flex().justify_center().child(icon_of_size(glyph.icon(), icon_side, window));
        let mut element = div()
            .id(selector)
            .debug_selector(|| selector.to_owned())
            .w(if is_framed { framed_width } else { side })
            .h(side)
            .flex()
            .items_center()
            .overflow_hidden()
            .cursor_default()
            .when(!is_menu_open, |resting| resting.tooltip(TooltipView::builder(TOOLTIP)))
            .on_mouse_down(
                MouseButton::Left,
                context.listener(|this, _, press_window, press_context| this.click_quick_action_glyph(press_window, press_context)),
            )
            .child(picture);
        if is_framed {
            let arrow_room = framed_width - side;
            let frame = div()
                .absolute()
                .inset_0()
                .border(to_pixels(metrics.editor_quick_action_border) * scale)
                .border_color(to_color(theme.colors.quick_action_border));
            let arrow = div().flex_none().w(arrow_room).flex().justify_center().overflow_hidden().child(icon_of_size("dropdown-arrow", icon_side, window));
            element = element.bg(to_color(theme.colors.menu_fill)).child(arrow).child(frame);
        }
        element
    }
}
