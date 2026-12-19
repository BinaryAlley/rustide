//! Drawing the [`EditorView`]: the text area, and the bottom bar with the zoom box, the horizontal scroll bar, the
//! caret position, the indentation and the line endings (EDITOR-041 to EDITOR-048).

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, AppContext as _, Bounds, Context, CursorStyle, Focusable as _, HitboxBehavior, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, Pixels, Render, Styled as _, Window, canvas, div, fill, point, px, size,
};
use rustide_commands::MenuItem;
use rustide_editor::{DisplayRow, EditorModel, visual_column};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, MenuPopup, MenuPopupEvent, icon, text_width, to_color, to_pixels};

use crate::{
    EditorView,
    completion_commands::OPEN_LIST_KEY_CONTEXT,
    editor_commands::{KEY_CONTEXT, ZOOM_PRESET_COMMANDS},
    editor_font::editor_font,
    editor_frame::{EditorFrame, Viewport},
    editor_geometry::{EditorGeometry, horizontal_thumb, to_count, to_float},
    editor_painter::{EditorPaint, paint_editor, text_area},
};

/// A caret position as wide as any the bottom bar makes room for, with seven digits for the line and for the column (EDITOR-039).
const WIDEST_CARET_POSITION: &str = "Ln: 9999999   Ch: 9999999";

impl EditorView {
    /// Returns the text area and its margins, painted from the model.
    fn render_text_area(&mut self, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> AnyElement {
        let Some(model) = self.model() else { return div().into_any_element() };
        let font = editor_font(&theme.fonts, window, context);
        let zoom = model.zoom();
        let font_size = px(theme.fonts.editor_size.get() * zoom.factor());
        let text_system = window.text_system();
        let character_width = text_system
            .advance(text_system.resolve_font(&font), font_size, 'm')
            .map_or_else(|_| f32::from(font_size) * 0.6, |advance| f32::from(advance.width));
        let snapshot = model.snapshot();
        let geometry = EditorGeometry::new(&theme.metrics, model.settings(), zoom, character_width, snapshot.line_count());
        let scroll_bar_width = theme.metrics.editor_scroll_bar_width.get();
        let size_now = self
            .text_bounds
            .get()
            .map_or_else(|| text_area(Bounds::new(point(px(0.0), px(0.0)), window.viewport_size()), scroll_bar_width).size, |bounds| bounds.size);
        let viewport =
            Viewport { scroll_top: self.scroll_top, scroll_left: self.scroll_left, width: f32::from(size_now.width), height: f32::from(size_now.height) };
        let frame = EditorFrame::build(model, &geometry, viewport);
        let display = model.outlining().display_map();
        let caret_row = display.row_of_line(snapshot.line_of(model.selection().head)).get();
        let metrics = &theme.metrics;
        let paint = EditorPaint {
            frame,
            geometry,
            colors: theme.colors.clone(),
            classification_styles: theme.classification_styles.clone(),
            font,
            font_size,
            caret_width: metrics.editor_caret_width.get(),
            caret_line_border: metrics.editor_caret_line_border.get(),
            guide_pattern: (metrics.editor_guide_dash.get() * geometry.scale, metrics.editor_guide_gap.get() * geometry.scale),
            scroll_bar: (scroll_bar_width, metrics.editor_scroll_thumb_width.get()),
            scroll_caret_mark: metrics.editor_scroll_caret_mark.get(),
            rows: (self.scroll_top, display.row_count(), caret_row),
            is_focused: self.focus_handle.is_focused(window),
            is_caret_visible: self.caret_blink.is_visible(),
            is_dragging: self.drag.is_some(),
            view: context.entity(),
            focus_handle: self.focus_handle.clone(),
        };
        self.geometry = Some(geometry);
        let recorded = Rc::clone(&self.text_bounds);
        div()
            .flex_1()
            .relative()
            .overflow_hidden()
            .track_focus(&self.focus_handle)
            .key_context(if self.completion.is_open() { OPEN_LIST_KEY_CONTEXT } else { KEY_CONTEXT })
            .on_mouse_down(MouseButton::Left, context.listener(Self::pointer_down))
            .on_scroll(context.listener(Self::wheel))
            .child(text_canvas(paint, recorded, scroll_bar_width))
            .into_any_element()
    }

    /// Returns the horizontal scroll bar, which fills the width and height it is given (EDITOR-039).
    fn render_horizontal_scroll_bar(&self, model: &EditorModel, theme: &Theme) -> AnyElement {
        let shown_columns = self.geometry.map_or(1, |geometry| self.text_bounds.get().map_or(1, |bounds| geometry.columns_in(f32::from(bounds.size.width))));
        let shown_columns = to_float(shown_columns);
        let scroll_left = self.scroll_left;
        let total_columns = to_float(self.visible_columns(model)).max(scroll_left + shown_columns).max(1.0);
        let thumb_color = to_color(theme.colors.scroll_bar_thumb);
        let thumb_height = to_pixels(theme.metrics.editor_horizontal_thumb_height);
        let thumb = canvas(
            |_, _, _| (),
            move |bounds, (), paint_window, _| {
                let (left, width) = horizontal_thumb(scroll_left, total_columns, shown_columns, f32::from(bounds.size.width));
                let origin = point(bounds.origin.x + px(left), bounds.origin.y + (bounds.size.height - thumb_height) / 2.0);
                paint_window.paint_quad(fill(Bounds::new(origin, size(px(width), thumb_height)), thumb_color));
            },
        );
        div()
            .debug_selector(|| "editor-horizontal-scroll-bar".to_owned())
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .child(thumb.size_full())
            .into_any_element()
    }

    /// Returns the room the bottom bar has for the horizontal scroll bar. It depends on the width of the editor only, never on the text, so that the scroll bar
    /// does not jump while the user types: the caret position counts as wide as [`WIDEST_CARET_POSITION`] (EDITOR-039).
    fn room_in_bottom_bar(&self, model: &EditorModel, theme: &Theme, window: &Window) -> f32 {
        let metrics = &theme.metrics;
        let width = self
            .text_bounds
            .get()
            .map_or_else(|| f32::from(window.viewport_size().width), |bounds| f32::from(bounds.size.width) + metrics.editor_scroll_bar_width.get());
        let text = |text: &str| f32::from(text_width(window, theme, text));
        let boxed = |item: &str| text(item) + 2.0 * (metrics.editor_bottom_bar_item_padding.get() + 1.0);
        let items =
            metrics.zoom_box_width.get() + text(WIDEST_CARET_POSITION) + boxed(model.settings().indentation.short_name()) + boxed(model.line_ending().name());
        width - items - 4.0 * metrics.editor_bottom_bar_gap.get()
    }

    /// Returns what is under the text: the horizontal scroll bar in a row of its own when the setting or the room says so, and the bottom bar, which has the
    /// scroll bar in it otherwise (EDITOR-039, EDITOR-041).
    fn render_bars(&self, model: &EditorModel, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> Vec<AnyElement> {
        let metrics = &theme.metrics;
        let scroll_bar = self.render_horizontal_scroll_bar(model, theme);
        let room = self.room_in_bottom_bar(model, theme, window);
        if !self.horizontal_scroll_bar.is_above_bottom_bar(room, metrics.editor_horizontal_scroll_bar_room.get()) {
            return vec![self.render_bottom_bar(scroll_bar, model, theme, window, context)];
        }
        let row = div()
            .h(to_pixels(metrics.editor_bottom_bar_height))
            .flex_none()
            .flex()
            .bg(to_color(theme.colors.scroll_bar_track))
            .child(scroll_bar)
            .child(div().flex_none().w(to_pixels(metrics.editor_scroll_bar_width)));
        let room_left = div().flex_1().into_any_element();
        vec![row.into_any_element(), self.render_bottom_bar(room_left, model, theme, window, context)]
    }

    /// Returns the bottom bar with `middle` between its left items and the caret position.
    fn render_bottom_bar(&self, middle: AnyElement, model: &EditorModel, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> AnyElement {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let position = format!("Ln: {}   Ch: {}", model.caret_line().get().saturating_add(1), model.caret_character_column().saturating_add(1));
        let boxed = |text: &'static str| {
            div()
                .px(to_pixels(metrics.editor_bottom_bar_item_padding))
                .border_1()
                .border_color(to_color(colors.zoom_box_border))
                .text_color(to_color(colors.editor_bottom_bar_text))
                .child(text)
        };
        let zoom_box = div()
            .id("editor-zoom-box")
            .debug_selector(|| "editor-zoom-box".to_owned())
            .w(to_pixels(metrics.zoom_box_width))
            .h_full()
            .flex()
            .items_center()
            .justify_between()
            .pl(px(2.0))
            .bg(to_color(colors.zoom_box_fill))
            .border_1()
            .border_color(to_color(colors.zoom_box_border))
            .text_color(to_color(colors.editor_bottom_bar_text))
            .child(div().flex_1().h_full().child(self.zoom_field.0.clone()))
            .child(icon("dropdown-arrow", window))
            .on_mouse_down(
                MouseButton::Left,
                context.listener(|this, zoom_event: &MouseDownEvent, zoom_window, zoom_context| this.open_zoom_menu(zoom_event, zoom_window, zoom_context)),
            );
        div()
            .debug_selector(|| "editor-bottom-bar".to_owned())
            .h(to_pixels(metrics.editor_bottom_bar_height))
            .flex_none()
            .flex()
            .items_center()
            .gap(to_pixels(metrics.editor_bottom_bar_gap))
            .bg(to_color(colors.editor_bottom_bar))
            .text_size(to_pixels(theme.fonts.user_interface_size))
            .font_family(theme.fonts.user_interface_family)
            .text_color(to_color(colors.editor_bottom_bar_text))
            .child(zoom_box)
            .child(middle)
            .child(position)
            .child(boxed(model.settings().indentation.short_name()))
            .child(boxed(model.line_ending().name()))
            .into_any_element()
    }

    /// Returns the widest visible line's columns, for the horizontal scroll bar.
    fn visible_columns(&self, model: &EditorModel) -> usize {
        let snapshot = model.snapshot();
        let display = model.outlining().display_map();
        let first = to_count(self.scroll_top);
        let count = self.page_rows().saturating_add(2);
        (first..first.saturating_add(count).min(display.row_count()))
            .filter_map(|row| snapshot.line_end(display.line_of_row(DisplayRow::new(row))))
            .map(|end| visual_column(&snapshot, end, model.settings().tab_size))
            .max()
            .unwrap_or_default()
    }

    /// Opens the zoom list under the zoom box (EDITOR-042).
    fn open_zoom_menu(&mut self, event: &MouseDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        // A press in the text field, which takes the focus itself, places the caret and opens no menu.
        if window.default_prevented() {
            return;
        }
        let items = ZOOM_PRESET_COMMANDS.into_iter().map(MenuItem::Command).collect();
        let popup = context.new(|popup_context| MenuPopup::new(items, event.position, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, popup_event: &MenuPopupEvent, popup_context| match popup_event {
            MenuPopupEvent::Dismissed => {
                this.zoom_menu = None;
                popup_context.notify();
            }
        });
        self.zoom_menu = Some((popup, subscription));
        context.notify();
    }
}

impl Render for EditorView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        // The view may have scrolled by the wheel or the scroll bar to text the semantic pass has not classified yet.
        self.refresh_semantics(context);
        let theme = ActiveTheme::of(context);
        let root = div().size_full().flex().flex_col().bg(to_color(theme.colors.editor_surface));
        let message = self.load_error().map(ToOwned::to_owned).or_else(|| self.model().is_none().then(|| format!("Opening {}...", self.file_path().display())));
        if let Some(message) = message {
            return root
                .track_focus(&self.focus_handle)
                .key_context(KEY_CONTEXT)
                .p(px(8.0))
                .text_color(to_color(theme.colors.text_secondary))
                .font_family(theme.fonts.user_interface_family)
                .text_size(to_pixels(theme.fonts.user_interface_size))
                .child(message);
        }
        self.follow_focus(self.focus_handle.is_focused(window), context);
        if !self.zoom_field.0.focus_handle(context).is_focused(window) {
            self.show_zoom(context);
        }
        let text_area = self.render_text_area(&theme, window, context);
        let bars = self.model().map_or_default(|model| self.render_bars(model, &theme, window, context));
        let completion_list = self.render_completion_list(&theme, window);
        root.child(text_area).children(bars).children(self.zoom_menu.as_ref().map(|(popup, _)| popup.clone())).children(completion_list)
    }
}

/// Returns the canvas that paints the text area from `paint`, records where the text area is in `recorded`, and shows
/// the text pointer over the text but not over the margins (EDITOR-059).
fn text_canvas(paint: EditorPaint, recorded: Rc<Cell<Option<Bounds<Pixels>>>>, scroll_bar_width: f32) -> impl IntoElement {
    let text_left = paint.geometry.text_left;
    let view = paint.view.clone();
    canvas(
        move |bounds, prepaint_window, app| {
            let area = text_area(bounds, scroll_bar_width);
            let before = recorded.replace(Some(area));
            if before.is_none_or(|known| known.size.width != area.size.width) {
                // What is drawn follows the width, such as the place of the horizontal scroll bar, but this frame was made for the width before.
                prepaint_window.defer(app, move |_, deferred_app| {
                    view.update(deferred_app, |drawn, view_context| {
                        drawn.reveal_waiting_place();
                        view_context.notify();
                    });
                });
            }
            let margins = px(text_left).min(area.size.width);
            let text_part = Bounds::new(point(area.origin.x + margins, area.origin.y), size(area.size.width - margins, area.size.height));
            prepaint_window.insert_hitbox(text_part, HitboxBehavior::Normal)
        },
        move |bounds, text_hitbox, paint_window, app| {
            paint_window.set_cursor_style(CursorStyle::IBeam, &text_hitbox);
            paint_editor(bounds, &paint, paint_window, app);
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
