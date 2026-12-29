//! The [`TreeNameField`] type: the text field in which the name of a row of a tree is edited (FILEOP-070, FILEOP-073, FILEOP-084, THEMEDARK-283).

use std::{cell::Cell, fmt, rc::Rc};

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Div, Entity, Focusable as _, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Pixels, SharedString, Styled as _, Window, anchored, canvas, deferred, div, px, size,
};
use rustide_theme::Theme;

use crate::{TextField, dialog_text_box::dialog_text_box_frame, text_measure::text_width, to_color, to_pixels};

/// How far above the other things of the window the box with the message is drawn.
const MESSAGE_PRIORITY: usize = 2;

/// How wide the border of [`dialog_text_box_frame`] is.
const FRAME_BORDER: f32 = 1.0;

/// How wide the border of a row of a tree is, inside of which its content is laid out.
const ROW_BORDER: f32 = 1.0;

/// The text field that a [`TreeView`](crate::TreeView) shows in the place of the name of one of its rows, while the owner has that name edited.
///
/// The owner makes the field, gives it the focus, and does what its events mean. The tree draws it, also while its row is scrolled out of view, so that it
/// keeps the focus and the keys. A press of the mouse in the field does nothing to the row.
#[derive(Clone)]
pub struct TreeNameField {
    /// The index of the row.
    pub row: usize,
    /// The field, whose text is the name.
    pub field: Entity<TextField>,
    /// Why the name cannot be used, which shows in a box below the field.
    pub message: Option<SharedString>,
    /// What a press of the mouse outside of the field does, before the press does anything else.
    pub on_press_outside: Rc<dyn Fn(&mut App)>,
}

impl fmt::Debug for TreeNameField {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TreeNameField").field("row", &self.row).field("message", &self.message).finish_non_exhaustive()
    }
}

impl TreeNameField {
    /// Returns the field in its row in a tree called `tree_name`: as wide as its text with some room, up to the edge of the tree, with the message below it. It
    /// begins at the upper edge of the row and covers the frame of the row there, so the row draws its frame below it.
    pub(crate) fn render(&self, tree_name: &str, theme: &Theme, window: &Window, app: &App) -> Div {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let inset = to_pixels(metrics.tree_name_field_text_inset);
        let mut frame = dialog_text_box_frame(self.field.focus_handle(app).is_focused(window), theme);
        if self.message.is_some() {
            frame = frame.border_color(to_color(colors.options_wrong_input_border));
        }
        let selector = format!("{tree_name}-name-field");
        let frame = frame
            .debug_selector(move || selector)
            .h(to_pixels(metrics.tree_name_field_height))
            .w(self.width(theme, window, app))
            .max_w_full()
            .on_mouse_down(MouseButton::Left, |_, _, press_app| press_app.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, press_app| press_app.stop_propagation())
            .child(self.text(theme).flex_1().min_w_0().h_full().px(inset))
            .children(self.message.clone().map(|message| message_box(message, tree_name, theme, window)));
        // The frame stands around the place of the name, so that the text does not move when the field opens and closes.
        let before_the_text = inset + px(FRAME_BORDER);
        // A field that reaches the edge of the tree ends one frame behind it, where the row cuts it off.
        let behind_the_edge = px(ROW_BORDER + FRAME_BORDER);
        div().flex_1().min_w_0().self_start().mt(px(-ROW_BORDER)).ml(-before_the_text).mr(-behind_the_edge).flex().flex_row().child(frame)
    }

    /// Returns an element without a size that keeps the field in the window, where nobody sees it, unless `is_in_row` says that its row was drawn. It comes
    /// after the rows, because which of them are in view is known only once they were laid out.
    pub(crate) fn render_out_of_view(&self, is_in_row: Rc<Cell<bool>>, theme: &Theme, window: &Window, app: &App) -> impl IntoElement + use<> {
        let (width, height) = (self.width(theme, window, app), to_pixels(theme.metrics.tree_row_height));
        let mut hidden = Some(self.text(theme).w(width).h(height).into_any_element());
        let prepare = move |bounds: Bounds<Pixels>, prepaint_window: &mut Window, prepaint_app: &mut App| -> Option<AnyElement> {
            let mut element = hidden.take().filter(|_| !is_in_row.get())?;
            let space = size(AvailableSpace::Definite(width), AvailableSpace::Definite(height));
            prepaint_window.with_content_mask(Some(nowhere(bounds)), |masked| element.prepaint_as_root(bounds.origin, space, masked, prepaint_app));
            Some(element)
        };
        let paint = |bounds: Bounds<Pixels>, prepared: Option<AnyElement>, paint_window: &mut Window, paint_app: &mut App| {
            if let Some(mut element) = prepared {
                paint_window.with_content_mask(Some(nowhere(bounds)), |masked| element.paint(masked, paint_app));
            }
        };
        canvas(prepare, paint).absolute().size_0()
    }

    /// Returns the field without its frame, which tells of a press of the mouse outside of it.
    fn text(&self, theme: &Theme) -> Div {
        let on_press_outside = Rc::clone(&self.on_press_outside);
        div()
            .line_height(to_pixels(theme.metrics.search_box_caret_height))
            .on_mouse_down_out(move |_, _, press_app| on_press_outside(press_app))
            .child(self.field.clone())
    }

    /// Returns how wide the field is with its frame: its text, the space before it, and the room after it, in which the caret stands.
    fn width(&self, theme: &Theme, window: &Window, app: &App) -> Pixels {
        let metrics = &theme.metrics;
        let text = text_width(window, theme, self.field.read(app).text()).ceil();
        text + to_pixels(metrics.tree_name_field_text_inset) + to_pixels(metrics.tree_name_field_room) + px(FRAME_BORDER) * 2.0
    }
}

/// Returns a mask at the place of `bounds` that lets nothing be seen or pressed.
fn nowhere(bounds: Bounds<Pixels>) -> ContentMask<Pixels> {
    ContentMask { bounds: Bounds::new(bounds.origin, size(px(0.0), px(0.0))) }
}

/// Returns the box with `message` directly below the field of a tree called `tree_name`, over everything else and inside the window.
fn message_box(message: SharedString, tree_name: &str, theme: &Theme, window: &Window) -> Div {
    let selector = format!("{tree_name}-name-field-message");
    let panel = div()
        .debug_selector(move || selector)
        .occlude()
        .max_w(window.viewport_size().width)
        .p(to_pixels(theme.metrics.dialog_text_box_text_inset))
        .bg(to_color(theme.colors.menu_fill))
        .border_1()
        .border_color(to_color(theme.colors.menu_border))
        .text_color(to_color(theme.colors.text_primary))
        .child(message);
    div().absolute().top_full().left_0().child(deferred(anchored().snap_to_window().child(panel)).with_priority(MESSAGE_PRIORITY))
}
