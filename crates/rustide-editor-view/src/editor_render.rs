//! Drawing the [`EditorView`]: the text area, and the bottom bar with the zoom box, the horizontal scroll bar, the
//! caret position, the indentation and the line endings (EDITOR-041 to EDITOR-048).

use std::{cell::Cell, mem, ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, AppContext as _, AvailableSpace, Bounds, Context, CursorStyle, Div, Focusable as _, HitboxBehavior, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, ParentElement as _, Pixels, Render, SharedString, Size, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    canvas, div, point, px, size,
};
use rustide_commands::MenuItem;
use rustide_editor::EditorModel;
use rustide_text::LineIndex;
use rustide_theme::{LogicalPixels, Theme, ThemeMetrics};
use rustide_user_interface::{
    ActiveTheme, ColoredMarks, MarkTrack, MenuPopup, MenuPopupEvent, ScrollArrow, SettingsRegistry, TooltipView, character_width, editor_font, icon,
    icon_of_size, text_width, to_color, to_pixels,
};

use crate::{
    EditorView,
    bottom_bar_items::{BottomBarItem, BottomBarItems, BottomBarWidths},
    caret_position::{caret_position_text, longest_caret_position},
    change_mark_press::change_mark_elements,
    change_tracking::{FrameChangeMark, ScrollBarChangeMark, ScrollBarLayout},
    clipboard_history_list::ClipboardList,
    comparison_frame::{ComparisonFrame, ComparisonMetrics, removed_lines_of},
    comparison_modes::DISPLAY_MODE,
    completion_commands::OPEN_LIST_KEY_CONTEXT,
    editor_commands::{KEY_CONTEXT, ZOOM_PRESET_COMMANDS},
    editor_context_menu::editor_context_menu,
    editor_frame::{EditorFrame, Viewport},
    editor_geometry::{EditorGeometry, horizontal_thumb, marked_part},
    editor_marks::EditorMarks,
    editor_painter::{ChangeMarkMetrics, EditorPaint, PaintedPlace, ScrollBarPresence, paint_editor, text_area},
    editor_view::PointerDrag,
    embedded_editor::EMBEDDED_KEY_CONTEXT,
    followed_settings::EditorSwitch,
    invisible_characters::InvisibleCharacterMarks,
    marked_blocks::{BoxStrip, HatchMetrics, TextInTabLook, blocks_in_frame, text_colors_of},
    quick_action_menu::WAITING_KEY_CONTEXT,
    reference_hint_button::{HintHitboxes, hint_font, hint_glyph},
    rename_box_commands::{OPEN_RENAME_KEY_CONTEXT, RENAME_OF_AGENT_KEY_CONTEXT},
    scroll_thumb::VerticalThumb,
    symbol_information::{OPEN_INFORMATION_KEY_CONTEXT, watch_pointer},
};

/// A caret position as wide as any the bottom bar makes room for, with seven digits for the line and for the column (EDITOR-039).
const WIDEST_CARET_POSITION: &str = "Ln: 9999999   Ch: 9999999";

impl EditorView {
    /// Returns the text area and its margins, painted from the model.
    #[expect(clippy::too_many_lines, reason = "everything that the text area paints is gathered in one place, field by field")]
    fn render_text_area(&mut self, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> AnyElement {
        self.follow_scroll_bar_marks(theme, window, context);
        self.uncover_caret();
        let Some(model) = self.model() else { return div().into_any_element() };
        let (font, font_size, geometry) = self.placed_font(model, theme, window, context);
        let viewport = self.viewport(theme, window);
        let mut frame = self.frame_of(model, &geometry, viewport);
        self.add_hint_parts(model, &mut frame, context);
        let (metrics, scroll_arrows) = (&theme.metrics, self.vertical_arrows(&theme.metrics, context));
        let scroll_bar_rows = (geometry.rows_in(viewport.height), scroll_arrows.track(viewport.height).length);
        let (change_marks, scroll_bar_change_marks, mark_tooltips) =
            self.change_mark_frame(theme, model, (&frame, &geometry), &context.weak_entity(), scroll_bar_rows);
        let (rests, is_pane_with_focus) = (self.rests_beside_other_text(), self.holds_focused_pane() && !self.rests_in_comparison());
        let blocks = self.look_in_tab.as_ref().map_or_default(|look| blocks_in_frame(&look.blocks, model, &frame, (&geometry, viewport), context));
        let of_marks = self.text_colors(model, &frame, (&geometry, viewport), &theme.colors);
        let paint = EditorPaint {
            text_colors: of_marks.into_iter().chain(text_colors_of(&blocks, &frame)).collect(),
            blocks: (blocks, HatchMetrics::of(metrics)),
            scroll_bar_presence: self.scroll_bar_presence(),
            searched_area: self.marks.searched_area(model, &frame, (&geometry, viewport)),
            marks: self.marks.behind_text(model, &frame, (&geometry, viewport), metrics.editor_caret_width.get(), &theme.colors),
            faded: self.faded_columns(model, &frame, geometry.columns_in(viewport.width).saturating_add(2)),
            invisible_characters: InvisibleCharacterMarks::in_frame(model, &frame, (&geometry, viewport), theme),
            diagnostic_lines: self.diagnostic_lines(model, &frame, geometry.columns_in(viewport.width).saturating_add(2)),
            diagnostic_line_thickness: metrics.editor_diagnostic_line_thickness.get() * geometry.scale,
            diagnostic_marks: self.diagnostic_marks(model, scroll_bar_layout(model, scroll_bar_rows, metrics.editor_scroll_mark_height)),
            scroll_bar_marks: self.scroll_bar_marks(context, |marks| marks.in_scroll_bar(&theme.colors)),
            line_bars: self.marks.line_bars(model, &frame, &theme.colors),
            line_bar_width: metrics.editor_line_bar_width.get() * geometry.scale,
            line_bars_in_scroll_bar: self.scroll_bar_marks(context, |marks| marks.line_bars_in_scroll_bar(&theme.colors)),
            line_bar_column: (metrics.editor_change_mark_scroll_width.get(), metrics.editor_line_bar_scroll_mark_width.get()),
            scroll_bar_mark_place: (metrics.editor_scroll_mark_left.get(), metrics.editor_scroll_mark_width.get()),
            change_marks,
            scroll_bar_change_marks,
            change_mark_metrics: ChangeMarkMetrics::of(metrics),
            difference_marks: self.difference_marks(model, scroll_bar_rows, theme),
            notes_margin: self.notes_margin(model, metrics, geometry.scale),
            comparison: comparison_in(model, &frame, (&geometry, viewport), theme, context),
            frame,
            sticky_lines: EditorFrame::default(),
            sticky_invisible_characters: Vec::new(),
            sticky_lines_border: metrics.sticky_lines_border.get(),
            geometry,
            colors: theme.colors.clone(),
            classification_styles: theme.classification_styles.clone(),
            font,
            font_size,
            caret_width: metrics.editor_caret_width.get(),
            caret_line_border: metrics.editor_caret_line_border.get(),
            guide_pattern: (metrics.editor_guide_dash.get() * geometry.scale, metrics.editor_guide_gap.get() * geometry.scale),
            scroll_bar: (metrics.editor_scroll_bar_width.get(), metrics.editor_scroll_thumb_width.get()),
            scroll_arrows,
            scroll_caret_mark: metrics.editor_scroll_caret_mark.get(),
            hint_font: hint_font(theme, model.zoom()),
            hint_glyph: hint_glyph(theme, model.zoom()),
            scrolled_height: self.scrolled_height(),
            rows: (self.scroll_top, self.offset_of_row(model.outlining().display_map().row_of_line(model.snapshot().line_of(model.selection().head)))),
            is_pane_with_focus,
            place: if self.drawn_over().is_some() { PaintedPlace::OverOtherText } else { PaintedPlace::Own },
            is_caret_shown: rests || (is_pane_with_focus && self.focus_handle.is_focused(window) && self.caret_blink.is_visible()),
            is_dragging: is_pane_with_focus && self.drag.is_some(),
            view: context.entity(),
            typing_receiver: self.typing_receiver.clone(),
            focus_handle: self.focus_handle.clone(),
        };
        let paint = Rc::new(self.with_sticky_lines(paint, model, viewport, theme));
        self.render_painted(paint, mark_tooltips, theme, window, context)
    }

    /// Returns the text area that `paint` paints, with what lies over it, of which `mark_tooltips` are the lowest.
    fn render_painted(
        &mut self,
        paint: Rc<EditorPaint>,
        mark_tooltips: Vec<AnyElement>,
        theme: &Theme,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> AnyElement {
        let scroll_bar_width = theme.metrics.editor_scroll_bar_width.get();
        if paint.place == PaintedPlace::OverOtherText {
            return self.render_removed_lines(paint, scroll_bar_width, context);
        }
        let Some(model) = self.model() else { return div().into_any_element() };
        let over_text = mark_tooltips.into_iter().chain(self.render_over_text(model, &paint, theme, window, context)).collect();
        let embedded_box = self.render_embedded_box(&paint, scroll_bar_width, theme, window, context);
        self.render_text_container(paint, scroll_bar_width, over_text, embedded_box, context)
    }

    /// Returns `root` with `message` in place of the text, which is not there yet or cannot be shown.
    fn render_message(&self, root: Div, message: String, theme: &Theme) -> Div {
        root.track_focus(&self.focus_handle)
            .key_context(KEY_CONTEXT)
            .p(px(8.0))
            .text_color(to_color(theme.colors.text_secondary))
            .font_family(theme.fonts.user_interface_family)
            .text_size(to_pixels(theme.fonts.user_interface_size))
            .child(message)
    }

    /// Returns whether the vertical scroll bar is drawn, which a feature can take away from a text of its tab (MERGEEDITOR-011).
    fn scroll_bar_presence(&self) -> ScrollBarPresence {
        if self.look_in_tab.as_ref().is_none_or(TextInTabLook::draws_scroll_bar) { ScrollBarPresence::Drawn } else { ScrollBarPresence::LeftOut }
    }

    /// Returns the font of the text and its size at the zoom of `model`, and where everything is with them.
    fn placed_font(&self, model: &EditorModel, theme: &Theme, window: &Window, app: &mut App) -> (gpui::Font, Pixels, EditorGeometry) {
        let font = editor_font(&theme.fonts, window, app);
        let font_size = px(theme.fonts.editor_size.get() * model.zoom().factor());
        let geometry = self.placed_geometry(model, &theme.metrics, character_width(&font, font_size, window), app);
        (font, font_size, geometry)
    }

    /// Returns the check boxes of the blocks in view, over the text canvas (MERGEEDITOR-030).
    fn render_block_boxes(&self, paint: &EditorPaint, theme: &Theme) -> Vec<AnyElement> {
        let Some(look) = &self.look_in_tab else { return Vec::new() };
        let left = match look.box_strip {
            BoxStrip::None => return Vec::new(),
            BoxStrip::BesideNumbers => paint.geometry.box_strip_left,
            BoxStrip::AtRightEdge => match self.text_bounds.get() {
                Some(bounds) => f32::from(bounds.size.width),
                None => return Vec::new(),
            },
        };
        paint.blocks.0.iter().flat_map(|block| block.render_box(left, look.box_strip, (&paint.geometry, theme))).collect()
    }

    /// Returns where everything is in this editor of `model`, or in the one that it draws over: its text is where that has its own (COMPARE-053).
    fn placed_geometry(&self, model: &EditorModel, metrics: &ThemeMetrics, cell_width: f32, app: &App) -> EditorGeometry {
        let below = self.drawn_over().and_then(|below| below.read(app).geometry);
        below.unwrap_or_else(|| self.geometry_of(model, metrics, cell_width))
    }

    /// Returns the part of the text that the text area shows now, and how large that area is.
    fn viewport(&self, theme: &Theme, window: &Window) -> Viewport {
        let size = self.text_area_size(theme, window);
        Viewport { scroll_top: self.scroll_top, scroll_left: self.scroll_left, width: f32::from(size.width), height: f32::from(size.height) }
    }

    /// Returns what of `model` is in `viewport`, with the line of the caret marked only while the setting for that is on.
    fn frame_of(&self, model: &EditorModel, geometry: &EditorGeometry, viewport: Viewport) -> EditorFrame {
        let mut frame = EditorFrame::build(model, geometry, viewport);
        if !self.followed_settings.is_on(EditorSwitch::HighlightCurrentLine) {
            frame.caret_line_top = None;
        }
        if self.drawn_over().is_some() {
            return removed_lines_of(frame, model);
        }
        if self.rests_in_comparison() && self.removed_lines_editor().is_some() {
            // The one caret of both texts is in a removed line.
            frame.caret_line_top = None;
        }
        frame
    }

    /// Returns the removed lines of a comparison over the editor of the other text, which has everything else (COMPARE-053). Only the rows of these lines take
    /// the mouse, and the wheel goes through them.
    fn render_removed_lines(&mut self, paint: Rc<EditorPaint>, scroll_bar_width: f32, context: &mut Context<'_, Self>) -> AnyElement {
        self.geometry = Some(paint.geometry);
        let recorded = Rc::clone(&self.text_bounds);
        let row_height = paint.geometry.line_height;
        let rows: Vec<AnyElement> = paint
            .frame
            .rows
            .iter()
            .map(|row| {
                let number = row.number;
                div()
                    .debug_selector(move || format!("comparison-removed-row-{number}"))
                    .absolute()
                    .left_0()
                    .right(px(scroll_bar_width))
                    .top(px(row.top))
                    .h(px(row_height))
                    .block_mouse_except_scroll()
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, context.listener(Self::pointer_down))
                    .on_mouse_down(MouseButton::Right, context.listener(Self::pointer_down_secondary))
                    .into_any_element()
            })
            .collect();
        // An element without a size has the focus, so that a press beside the rows is none on this editor.
        let keys = div().absolute().size_0().track_focus(&self.focus_handle).on_key_down(context.listener(Self::context_menu_key_down));
        let with_keyboard = paint.is_pane_with_focus;
        let shown = context.entity();
        let corner = with_keyboard.then(|| {
            self.corner.render(scroll_bar_width, move |app| {
                shown.update(app, |view, shown_context| {
                    view.reveal_waiting_place();
                    shown_context.notify();
                });
            })
        });
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .child(text_canvas(paint, recorded, scroll_bar_width))
            .children(rows)
            .child(self.with_key_contexts(keys).absolute().size_0())
            .children(corner.flatten())
            .into_any_element()
    }

    /// Returns what lies over the text canvas, from the lowest to the uppermost: icons, the notes behind lines, the button beside a statement, the marked
    /// block, the arrows of the scroll bar, the embedded editor, the sticky lines and the caret that shows where dragged text would go.
    fn render_over_text(
        &self,
        model: &EditorModel,
        paint: &Rc<EditorPaint>,
        theme: &Theme,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let scroll_bar_width = theme.metrics.editor_scroll_bar_width.get();
        let mut elements = self.render_indicator_margin(paint, theme, window, context);
        elements.extend(self.render_margin_notes(paint, window, context));
        elements.extend(self.render_inheritance_icons(paint, theme, window, context));
        elements.extend(self.render_quick_action_glyph(paint, theme, window, context));
        elements.extend(render_bar_tooltips(model, paint));
        elements.extend(self.render_mark_icons(model, paint, theme, window));
        elements.extend(Self::render_hint_parts(paint, window));
        elements.extend(self.render_line_notes(model, paint, theme));
        elements.extend(self.render_mark_note(model, paint, theme, window));
        elements.extend(Self::render_hint_tooltips(paint, window));
        elements.extend(self.render_statement_button(model, paint, theme, window, context));
        elements.extend(self.render_marked_block(&paint.geometry, theme));
        if paint.scroll_bar_presence == ScrollBarPresence::Drawn {
            elements.extend(self.render_vertical_arrows(scroll_bar_width, theme, context));
        }
        elements.extend(self.render_block_boxes(paint, theme));
        elements.extend(self.render_embedded(&paint.geometry, scroll_bar_width, theme, window, context));
        elements.extend(self.render_sticky_lines(paint, scroll_bar_width, context));
        elements.extend(self.render_drop_caret(&paint.geometry, theme));
        elements
    }

    /// Returns the icons that marks have in the margin left of the line numbers, over the text canvas: each in the middle of that margin and of the row of
    /// the line in which its mark begins (DEBUGRUN-040).
    fn render_mark_icons(&self, model: &EditorModel, paint: &EditorPaint, theme: &Theme, window: &Window) -> Vec<AnyElement> {
        let geometry = &paint.geometry;
        if !geometry.has_indicator_margin() {
            return Vec::new();
        }
        let side = theme.metrics.icon_size.get() * geometry.scale;
        let left = geometry.indicator_left + (geometry.indicator_width() - side) / 2.0;
        let in_margin = self.marks.margin_icons(model, &paint.frame);
        in_margin
            .into_iter()
            .map(|(line, row_top, name)| {
                let selector = format!("editor-mark-icon-{line}");
                let top = row_top + (geometry.line_height - side) / 2.0;
                let drawn = icon_of_size(name, LogicalPixels::new(side), window);
                let placed = div().absolute().left(px(left)).top(px(top)).child(drawn);
                match self.marks.icon_tooltip(name) {
                    Some(told) => {
                        let id = gpui::ElementId::Name(format!("{selector}-{name}").into());
                        placed.id(id).debug_selector(move || selector).tooltip(TooltipView::builder(told)).into_any_element()
                    }
                    None => placed.debug_selector(move || selector).into_any_element(),
                }
            })
            .collect()
    }

    /// Returns the words that marks have behind lines in view, over the text canvas and cut off where the text is, or `None` while there are none
    /// (DEBUGRUN-042). They are elements of their own, so that the text, its width and the horizontal scroll bar know nothing of them.
    fn render_line_notes(&self, model: &EditorModel, paint: &EditorPaint, theme: &Theme) -> Option<AnyElement> {
        let told = self.marks.words_after_lines(model, &paint.frame);
        if told.is_empty() {
            return None;
        }
        let geometry = &paint.geometry;
        let gap = theme.metrics.editor_line_note_gap.get() * geometry.scale;
        // The icon of a note stands between the text and the words (DEBUGRUN-060).
        let icon_room = (theme.metrics.mark_note_gap.get() + theme.metrics.icon_size.get()) * geometry.scale;
        let icon_rows: Vec<usize> = self.marks.notes_after_lines(model, &paint.frame).into_iter().map(|(row, _)| row.number).collect();
        let notes = told.into_iter().filter_map(|(row, words)| {
            let beside_icon = if icon_rows.contains(&row.number) { icon_room } else { 0.0 };
            let left = self.line_end_x(model, geometry, row.number)? - geometry.text_left + beside_icon + gap;
            let selector = format!("editor-line-note-{}", row.number);
            let note = div().debug_selector(move || selector).absolute().left(px(left)).top(px(row.top)).h(px(geometry.line_height));
            Some(note.flex().items_center().whitespace_nowrap().child(words))
        });
        let area = div().absolute().left(px(geometry.text_left)).right(px(paint.scroll_bar.0)).top_0().bottom_0().overflow_hidden();
        let styled = area.font_family(theme.fonts.user_interface_family).text_size(px(theme.fonts.line_note_size.get() * geometry.scale));
        Some(styled.text_color(to_color(theme.colors.line_note_text)).children(notes).into_any_element())
    }

    /// Returns the change marks of the margin and of the scroll bar for the frame, and an invisible element with a tooltip over each margin mark
    /// (EDITOR-038, EDITOR-133), which `view` follows a press on. The scroll bar shows `visible` rows and its track is `track` high.
    fn change_mark_frame(
        &self,
        theme: &Theme,
        model: &EditorModel,
        (frame, geometry): (&EditorFrame, &EditorGeometry),
        view: &WeakEntity<Self>,
        (visible, track): (usize, f32),
    ) -> (Vec<FrameChangeMark>, Rc<[ScrollBarChangeMark]>, Vec<AnyElement>) {
        let metrics = &theme.metrics;
        let triangle_height = metrics.editor_change_mark_triangle_height.get() * geometry.scale;
        let mut marks = if geometry.has_selection_margin() {
            self.change_tracking.frame_marks(model, frame, geometry, self.scroll_top, triangle_height)
        } else {
            Vec::new()
        };
        let layout = scroll_bar_layout(model, (visible, track), metrics.editor_change_mark_scroll_min_height);
        let scroll_bar = self.change_tracking.scroll_bar_marks(model.outlining().display_map(), model.snapshot().line_count(), layout);
        let pressed = (!self.embedding.is_inside()).then_some(view);
        marks.extend(self.mark_beside_comparison(geometry).filter(|_| geometry.has_selection_margin()));
        let tooltips = change_mark_elements(&marks, geometry, pressed);
        (marks, scroll_bar, tooltips)
    }

    /// Returns the text area with what is `over_text`, the embedded box and the corner box around it, painted with `paint` (EDITOR-133, PEEK-018). Of a split
    /// editor, the pane with the focus has the corner box, and the wheel scrolls or zooms the pane that the pointer is over (SPLIT-011, SPLIT-015, SPLIT-022).
    /// A press in the text of either pane gives the editor the keyboard focus, and the keys are bound in the same contexts whichever pane the focus came
    /// through.
    fn render_text_container(
        &mut self,
        paint: Rc<EditorPaint>,
        scroll_bar_width: f32,
        over_text: Vec<AnyElement>,
        embedded_box: Option<AnyElement>,
        context: &mut Context<'_, Self>,
    ) -> AnyElement {
        self.geometry = Some(paint.geometry);
        let recorded = Rc::clone(&self.text_bounds);
        let is_pane_with_focus = paint.is_pane_with_focus;
        let text = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .track_focus(&self.focus_handle)
            .on_mouse_down(MouseButton::Left, context.listener(Self::pointer_down))
            .on_mouse_down(MouseButton::Right, context.listener(Self::pointer_down_secondary))
            .on_key_down(context.listener(Self::context_menu_key_down))
            .child(text_canvas(paint, recorded, scroll_bar_width))
            .children(over_text);
        let removed_lines = self.removed_lines_editor().map(|editor| div().absolute().inset_0().child(editor));
        let area = div().debug_selector(|| "editor-text-area".to_owned()).flex_1().min_h_0().relative();
        if !is_pane_with_focus {
            let text = self.with_key_contexts(text.on_scroll(context.listener(Self::wheel_in_other_pane)));
            return area.child(text).children(removed_lines).children(embedded_box).into_any_element();
        }
        let text = self.with_key_contexts(text.on_scroll(context.listener(Self::wheel)));
        let shown = context.entity();
        let corner = self.corner.render(scroll_bar_width, move |app| {
            shown.update(app, |view, shown_context| {
                view.reveal_waiting_place();
                shown_context.notify();
            });
        });
        area.child(text).children(removed_lines).children(embedded_box).children(corner).into_any_element()
    }

    /// Returns one pane of the editor: the text area and what is under it.
    pub(crate) fn render_pane(&mut self, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Vec<AnyElement> {
        self.find_statements_for_button(context);
        let mut pane = vec![self.render_text_area(theme, window, context)];
        self.place_horizontal_scroll_bar(theme, window);
        self.follow_selection_count(theme, window);
        if let Some(model) = self.model() {
            pane.extend(self.render_bars(model, theme, window, context));
        }
        pane
    }

    /// Follows where the keyboard is: in the text, in the box of an open rename, or in a menu.
    fn follow_keyboard(&mut self, window: &Window, context: &mut Context<'_, Self>) {
        self.follow_rename_focus(window, context);
        self.follow_focus(self.focus_handle.is_focused(window), context);
        self.make_way_for_menus(window, context);
    }

    /// Returns the size of the text area as it was drawn last, or what it will be about before that.
    fn text_area_size(&self, theme: &Theme, window: &Window) -> Size<Pixels> {
        let window_area = || text_area(Bounds::new(point(px(0.0), px(0.0)), window.viewport_size()), theme.metrics.editor_scroll_bar_width.get());
        self.text_bounds.get().unwrap_or_else(window_area).size
    }

    /// Returns `text` with the contexts that its keys are bound by. Those of a quick action that is waited for come before all others, because its context is
    /// the inner one (QUICKACT-006): the box at the pointer can still be open then (QUICKACT-005). That box comes next (SYMINFO-002), then the one about
    /// parameters, then an open rename, but not before the completion list (RENAME-018), and the window of a note has that place when nothing else is open in
    /// the text (DEBUGRUN-061).
    fn with_key_contexts(&self, text: Div) -> Div {
        let inner = if self.quick_actions.is_waited_for() {
            Some(WAITING_KEY_CONTEXT)
        } else if self.information.is_open() {
            Some(OPEN_INFORMATION_KEY_CONTEXT)
        } else if let Some(parameters) = self.parameter_info.key_context().filter(|_| !self.completion.is_open()) {
            // While the completion list is open, Esc, Up and Down are its keys (PARAMINFO-003, PARAMINFO-008).
            Some(parameters)
        } else if self.rename_box.is_some() && !self.completion.is_open() {
            Some(if self.is_rename_in_use() { OPEN_RENAME_KEY_CONTEXT } else { RENAME_OF_AGENT_KEY_CONTEXT })
        } else {
            self.note_key_context()
        };
        let text = if let Some(context) = inner { text.key_context(context) } else { text };
        div().size_full().key_context(self.text_key_context().as_str()).child(text)
    }

    /// Returns the words that keys pressed in the text are bound by: its own, and that of the box in the corner.
    fn text_key_context(&self) -> SharedString {
        let own = if self.completion.is_open() { OPEN_LIST_KEY_CONTEXT } else { KEY_CONTEXT };
        let context = self.corner.key_context(own);
        if self.embedding.is_inside() { format!("{context} {EMBEDDED_KEY_CONTEXT}").into() } else { context }
    }

    /// Brings the marks in the vertical scroll bar up to date with the text, also those in the removed lines that are drawn over it (COMPARE-053).
    fn follow_scroll_bar_marks(&mut self, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) {
        if self.drawn_over().is_some() {
            return;
        }
        let height = f32::from(self.text_area_size(theme, window).height);
        let length = self.vertical_arrows(&theme.metrics, context).track(height).length;
        let mark_height = theme.metrics.editor_scroll_mark_height.get();
        let line_mark_height = theme.metrics.editor_line_bar_scroll_mark_height.get();
        let visible = self.geometry.map_or(1, |geometry| geometry.rows_in(height));
        let (top, marked_height) = marked_part(self.scrolled_height(), visible, length, mark_height);
        let place = |hint_height| MarkTrack { top, height: marked_height, mark_height, line_mark_height, hint_height };
        self.place_scroll_bar_marks(place(self.hint_height));
        if let Some(removed) = self.removed_lines_editor() {
            removed.update(context, |view, _| view.place_scroll_bar_marks(place(view.hint_height)));
        }
    }

    /// Places the marks of this text in the vertical scroll bar with the track `track`.
    fn place_scroll_bar_marks(&mut self, track: MarkTrack) {
        let mut marks = mem::take(&mut self.marks);
        if let Some(model) = self.model() {
            marks.follow_scroll_bar(model, track);
        }
        self.marks = marks;
    }

    /// Returns what `read` returns of the marks in the vertical scroll bar: those of this text and those in the removed lines that are drawn over it
    /// (COMPARE-053).
    fn scroll_bar_marks(&self, app: &App, read: impl Fn(&EditorMarks) -> Vec<ColoredMarks<Range<f32>>>) -> Vec<ColoredMarks<Range<f32>>> {
        let in_removed_lines = self.removed_lines_editor().map_or_default(|removed| read(&removed.read(app).marks));
        read(&self.marks).into_iter().chain(in_removed_lines).collect()
    }

    /// Returns the horizontal scroll bar with its arrows, which fills the width and height it is given (EDITOR-039) and takes the mouse (EDITOR-137,
    /// EDITOR-138).
    fn render_horizontal_scroll_bar(&self, model: &EditorModel, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let scroll_left = self.scroll_left;
        let (total_columns, shown_columns) = self.scrolled_columns(model);
        let lit_color = to_color(theme.colors.scroll_bar_thumb_lit);
        let is_held = matches!(self.drag, Some(PointerDrag::HorizontalThumb(_))) && self.holds_focused_pane();
        let thumb_color = if is_held { lit_color } else { to_color(theme.colors.scroll_bar_thumb) };
        let thumb_id = self.name_in_pane("editor-horizontal-scroll-thumb");
        let thumb_height = to_pixels(theme.metrics.editor_horizontal_thumb_height);
        // Each pane of a split editor has a bar, so the place of this one goes with a press on it.
        let drawn_place = Rc::new(Cell::new(Bounds::default()));
        let pressed_place = Rc::clone(&drawn_place);
        // How long the thumb is follows from the width the track is given, so it is made once that is known.
        let thumb = canvas(
            move |bounds, prepaint_window, app| {
                drawn_place.set(bounds);
                let (left, width) = horizontal_thumb(scroll_left, total_columns, shown_columns, f32::from(bounds.size.width));
                let origin = point(bounds.origin.x + px(left), bounds.origin.y + (bounds.size.height - thumb_height) / 2.0);
                let shape = div().id(thumb_id).debug_selector(|| "editor-horizontal-scroll-thumb".to_owned()).w(px(width)).h(thumb_height).bg(thumb_color);
                let mut drawn = shape.hover(move |style| style.bg(lit_color)).into_any_element();
                drawn.prepaint_as_root(origin, size(px(width), thumb_height).map(AvailableSpace::Definite), prepaint_window, app);
                drawn
            },
            |_, mut drawn, paint_window, app| drawn.paint(paint_window, app),
        );
        let track = div()
            .debug_selector(|| "editor-horizontal-scroll-track".to_owned())
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .child(thumb.size_full())
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |view, event: &MouseDownEvent, window, press_context| {
                    view.horizontal_scroll_bar_down(event.position, pressed_place.get(), window, press_context);
                }),
            );
        div()
            .debug_selector(|| "editor-horizontal-scroll-bar".to_owned())
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .overflow_hidden()
            .child(self.render_horizontal_arrow(ScrollArrow::Left, theme, context))
            .child(track)
            .child(self.render_horizontal_arrow(ScrollArrow::Right, theme, context))
            .into_any_element()
    }

    /// Returns the width of the bottom bar.
    fn bottom_bar_width(&self, theme: &Theme, window: &Window) -> f32 {
        let of_text = |bounds: Bounds<Pixels>| f32::from(bounds.size.width) + theme.metrics.editor_scroll_bar_width.get();
        self.text_bounds.get().map_or_else(|| f32::from(window.viewport_size().width), of_text)
    }

    /// Returns how wide the items of the bottom bar are. What is left beside them for the horizontal scroll bar depends on the width of the editor only, never
    /// on the text, so that the scroll bar does not jump while the user types or selects: the caret position counts as wide as [`WIDEST_CARET_POSITION`]
    /// (EDITOR-039), and what is there only for a while, how much is selected and that typing overwrites, does not count (SELCOUNT-003).
    fn bottom_bar_widths(&self, model: &EditorModel, theme: &Theme, window: &Window) -> BottomBarWidths {
        let metrics = &theme.metrics;
        let text = |text: &str| f32::from(text_width(window, theme, text));
        let boxed = |item: &str| text(item) + 2.0 * (metrics.editor_bottom_bar_item_padding.get() + 1.0);
        let gap = metrics.editor_bottom_bar_gap.get();
        let in_context = |item, width: f32| if self.followed_settings.shows_in_bottom_bar(item) { width + gap } else { 0.0 };
        let widest_caret_position = text(WIDEST_CARET_POSITION);
        BottomBarWidths {
            zoom_box: metrics.zoom_box_width.get() + gap,
            file_health: self.file_health_room(theme, window),
            widest_caret_position: in_context(EditorSwitch::ShowCaretPosition, widest_caret_position),
            caret_position: in_context(EditorSwitch::ShowCaretPosition, f32::from(self.caret_position_room.width()).max(widest_caret_position)),
            indentation: in_context(EditorSwitch::ShowIndentation, boxed(model.settings().indentation.short_name())),
            line_ending: in_context(EditorSwitch::ShowLineEndings, boxed(model.line_ending().name())),
            split_button: if self.has_side_split_button() { metrics.editor_scroll_bar_width.get() + gap } else { 0.0 },
        }
    }

    /// Decides whether the horizontal scroll bar is in this frame, where, how much room the caret position beside it takes, and which items the bottom bar has
    /// room for (EDITOR-039, EDITOR-136, SPLIT-037).
    fn place_horizontal_scroll_bar(&mut self, theme: &Theme, window: &Window) {
        let Some(model) = self.model() else { return };
        let is_shown = self.needs_horizontal_scroll_bar(model, self.scroll_left);
        let longest = longest_caret_position(model.snapshot().line_count(), model.widest_columns());
        self.caret_position_room.fit(longest, theme, window);
        let Some(measured) = self.model() else { return };
        let (width, widths) = (self.bottom_bar_width(theme, window), self.bottom_bar_widths(measured, theme, window));
        self.bottom_bar_room = widths.room_in(width);
        self.bottom_bar_items = BottomBarItems::fitting(width, &widths);
        self.horizontal_scroll_bar.draw(is_shown, self.bottom_bar_room, &theme.metrics);
    }

    /// Returns what is under the text: the horizontal scroll bar, while it is shown, in a row of its own when the setting or the room says so, and the bottom
    /// bar, which has the scroll bar in it otherwise (EDITOR-039, EDITOR-041). Without a scroll bar its place in the bottom bar stays empty.
    fn render_bars(&self, model: &EditorModel, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> Vec<AnyElement> {
        let empty = || div().flex_1().into_any_element();
        if !self.horizontal_scroll_bar.is_shown() {
            return vec![self.render_bottom_bar(empty(), model, theme, window, context)];
        }
        let scroll_bar = self.render_horizontal_scroll_bar(model, theme, context);
        let Some(height) = self.horizontal_scroll_bar.row_height() else {
            return vec![self.render_bottom_bar(scroll_bar, model, theme, window, context)];
        };
        let row = div()
            .h(px(height))
            .flex_none()
            .flex()
            .bg(to_color(theme.colors.scroll_bar_track))
            .child(scroll_bar)
            .child(div().flex_none().w(to_pixels(theme.metrics.editor_scroll_bar_width)));
        vec![row.into_any_element(), self.render_bottom_bar(empty(), model, theme, window, context)]
    }

    /// Returns the bottom bar with `middle` between its left items and those that tell about the text.
    fn render_bottom_bar(&self, middle: AnyElement, model: &EditorModel, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> AnyElement {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        // An editor between the lines of another one zooms with the wheel and the commands, and has no zoom box (PEEK-005, COMPARE-087).
        // Of the texts of a merge only the result has one (MERGEEDITOR-011).
        let may_have_zoom_box = !self.embedding.is_between_lines() && self.look_in_tab.as_ref().is_none_or(|look| look.has_zoom_box);
        let has_zoom_box = may_have_zoom_box && self.bottom_bar_items.contains(BottomBarItem::ZoomBox);
        let zoom_box = has_zoom_box.then(|| {
            div()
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
                )
        });
        div()
            .debug_selector(|| "editor-bottom-bar".to_owned())
            .h(to_pixels(metrics.editor_bottom_bar_height))
            .flex_none()
            .flex()
            .items_center()
            .overflow_hidden()
            .gap(to_pixels(metrics.editor_bottom_bar_gap))
            .bg(to_color(colors.editor_bottom_bar))
            .text_size(to_pixels(theme.fonts.user_interface_size))
            .font_family(theme.fonts.user_interface_family)
            .text_color(to_color(colors.editor_bottom_bar_text))
            .children(zoom_box)
            .children(self.render_file_health(theme, window))
            .child(middle)
            .children(self.render_editing_context(model, theme, window))
            .children(self.render_side_split_button(theme, window, context))
            .into_any_element()
    }

    /// Returns the items at the right end of the bottom bar that the settings ask for: the caret position, what typing does, the indentation and the line
    /// ending (EDITOR-041). The dialog Preview Changes has only the caret position (QUICKACT-011).
    fn render_editing_context(&self, model: &EditorModel, theme: &Theme, window: &Window) -> Vec<AnyElement> {
        let shows = |item: EditorSwitch| self.followed_settings.shows_in_bottom_bar(item);
        let boxed = |selector: &'static str, text: &'static str| {
            div()
                .debug_selector(move || selector.to_owned())
                .px(to_pixels(theme.metrics.editor_bottom_bar_item_padding))
                .border_1()
                .border_color(to_color(theme.colors.zoom_box_border))
                .text_color(to_color(theme.colors.editor_bottom_bar_text))
                .child(text)
                .into_any_element()
        };
        let position = shows(EditorSwitch::ShowCaretPosition).then(|| {
            let text = caret_position_text(model.caret_line().get().saturating_add(1), model.caret_character_column().saturating_add(1));
            let place = div().debug_selector(|| "editor-caret-position".to_owned()).whitespace_nowrap().child(text);
            if self.bottom_bar_items.contains(BottomBarItem::WholeCaretPosition) {
                place.min_w(self.caret_position_room.width()).flex().justify_end().into_any_element()
            } else {
                place.min_w_0().overflow_hidden().into_any_element()
            }
        });
        let selection_count = self.render_selection_count(model, theme, window);
        let typing_mode = self.render_typing_mode(theme, window);
        let tells_format = !self.embedding.is_after_change();
        let has_format = |switch, item| tells_format && shows(switch) && self.bottom_bar_items.contains(item);
        let indentation = has_format(EditorSwitch::ShowIndentation, BottomBarItem::Indentation)
            .then(|| boxed("editor-indentation", model.settings().indentation.short_name()));
        let line_ending = has_format(EditorSwitch::ShowLineEndings, BottomBarItem::LineEnding).then(|| boxed("editor-line-ending", model.line_ending().name()));
        selection_count.into_iter().chain(position).chain(typing_mode).chain(indentation).chain(line_ending).collect()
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

/// Returns how marks that are at least `mark_height` high are laid out in the scroll bar of `model`, which shows `visible` rows and whose track is `track`
/// high.
fn scroll_bar_layout(model: &EditorModel, (visible, track): (usize, f32), mark_height: LogicalPixels) -> ScrollBarLayout {
    ScrollBarLayout { rows: model.outlining().display_map().row_count().max(1), visible, track, minimum: mark_height.get() }
}

impl EditorView {
    /// Draws the text of an editor over another one, which has the bars, the margins and the background.
    fn render_drawn_over(&mut self, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Div {
        let lines = self.render_text_area(theme, window, context);
        let information = self.render_information(theme, window, context);
        div()
            .size_full()
            .child(lines)
            .children(self.context_menu.as_ref().map(|(popup, _)| popup.clone()))
            .children(information)
            .children(self.reference_list_box.clone())
            .children(self.hint_box_view.clone())
            .children(self.clipboard_list.as_ref().and_then(ClipboardList::popup))
    }
}

impl Render for EditorView {
    #[expect(clippy::too_many_lines, reason = "what an editor follows and draws has an order, which reads best in one place")]
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        if let Some(position) = self.pending_context_menu.take() {
            Self::defer_open_context_menu(editor_context_menu, position, window, context);
        }
        // The view may have scrolled by the wheel or the scroll bar to text the semantic pass has not classified yet.
        self.refresh_semantics(context);
        self.follow_window(window.is_window_active(), context);
        self.take_wanted_focus(window, context);
        // Behind that, so that the list keeps the keyboard when it opens in the place of another menu.
        self.sync_clipboard_list(window, context);
        self.sync_inheritance_menu(window, context);
        self.sync_reference_list(window, context);
        self.sync_hint_box(window, context);
        self.sync_quick_action_menu(window, context);
        self.follow_navigation_focus(self.focus_handle.is_focused(window));
        self.take_wanted_navigation_focus(window, context);
        let mut theme = ActiveTheme::of(context);
        if self.embedding.is_in_editor() {
            // An embedded editor is the same editor on another background (PEEK-005).
            theme.colors.editor_surface = theme.colors.embedded_editor_surface;
        }
        if let Some((look, model)) = self.look_in_tab.as_ref().zip(self.model()) {
            theme.metrics.editor_scroll_bar_width = look.right_edge_width(&theme.metrics, model.zoom());
        }
        self.follow_embedded(&theme.metrics, window, context);
        let root = div().size_full().flex().flex_col().bg(to_color(theme.colors.editor_surface));
        let message = self.load_error().map(ToOwned::to_owned).or_else(|| self.model().is_none().then(|| format!("Opening {}...", self.file_path().display())));
        if let Some(message) = message {
            return self.render_message(root, message, &theme);
        }
        self.follow_keyboard(window, context);
        if !self.zoom_field.0.focus_handle(context).is_focused(window) {
            self.show_zoom(context);
        }
        self.follow_hint_height(&theme.metrics);
        if self.drawn_over().is_some() {
            return self.render_drawn_over(&theme, window, context);
        }
        let text_bars = self.render_text_bars(&theme, window, context);
        let navigation_bar = self.render_navigation_bar(&theme, window, context);
        let panes = self.render_panes(&theme, window, context);
        let navigation_popup = self.render_navigation_popup(&theme, window, context);
        let parameter_info = self.render_parameter_info(&theme, window);
        let completion_list = self.render_completion_list(&theme, window, context);
        let information = self.render_information(&theme, window, context);
        let note_window = self.render_note_window(&theme, window);
        let inheritance_menu = self.inheritance_menu.as_ref().map(|(popup, _)| popup.clone());
        let text_drag = self.render_text_drag(&theme, window, context);
        self.with_drag_keys(root, context)
            .children(text_bars)
            .children(navigation_bar)
            .children(panes)
            .children(self.render_split_drag(context))
            .children(text_drag)
            .children(self.render_embedded_drag(context))
            .children(self.zoom_menu.as_ref().map(|(popup, _)| popup.clone()))
            .children(self.context_menu.as_ref().map(|(popup, _)| popup.clone()))
            .children(navigation_popup)
            .children(note_window)
            // Before the list, which goes where the box leaves room.
            .children(parameter_info)
            .children(completion_list)
            .children(information)
            .children(self.render_rename_box(&theme, window, context))
            .children(inheritance_menu)
            .children(self.reference_list_box.clone())
            .children(self.hint_box_view.clone())
            .children(self.quick_action_popup.as_ref().map(|open| open.popup.clone()))
            .children(self.clipboard_list.as_ref().and_then(ClipboardList::popup))
    }
}

/// Returns what a comparison with another text adds to `frame`, that of `model` at `geometry` in `viewport`, with its sizes, while there is one.
fn comparison_in(
    model: &EditorModel,
    frame: &EditorFrame,
    (geometry, viewport): (&EditorGeometry, Viewport),
    theme: &Theme,
    app: &App,
) -> Option<(ComparisonFrame, ComparisonMetrics)> {
    let found = ComparisonFrame::build(model, frame, geometry, viewport)?;
    Some((found, ComparisonMetrics::of(&theme.metrics, geometry.scale, SettingsRegistry::get(app, &DISPLAY_MODE))))
}

/// Returns the canvas that paints the text area from `paint`, records where the text area is in `recorded`, and shows
/// the text pointer over the text but not over the margins (EDITOR-059).
fn text_canvas(paint: Rc<EditorPaint>, recorded: Rc<Cell<Option<Bounds<Pixels>>>>, scroll_bar_width: f32) -> impl IntoElement {
    let (text_left, place) = (paint.geometry.text_left, paint.place);
    let (view, watched_view) = (paint.view.clone(), paint.is_pane_with_focus.then(|| paint.view.clone()));
    let placed = Rc::clone(&paint);
    canvas(
        move |bounds, prepaint_window, app| {
            let area = text_area(bounds, scroll_bar_width);
            let before = recorded.replace(Some(area));
            if before.is_none_or(|known| known.size != area.size) {
                // What is drawn follows the size, such as the place of the horizontal scroll bar and the number of rows, but this frame was made for the one
                // before.
                prepaint_window.defer(app, move |_, deferred_app| {
                    view.update(deferred_app, |drawn, view_context| {
                        drawn.reveal_waiting_place();
                        view_context.notify();
                    });
                });
            }
            let margins = px(text_left).min(area.size.width);
            let text_height = if place == PaintedPlace::OverOtherText { px(0.0) } else { area.size.height };
            let text_part = Bounds::new(point(area.origin.x + margins, area.origin.y), size(area.size.width - margins, text_height));
            let text_hitbox = prepaint_window.insert_hitbox(text_part, HitboxBehavior::Normal);
            let hint_hitboxes = HintHitboxes::new(&placed, area.left(), text_part, prepaint_window);
            (text_hitbox, hint_hitboxes, VerticalThumb::new(bounds, &placed, prepaint_window))
        },
        move |bounds, (text_hitbox, hint_hitboxes, thumb), paint_window, app| {
            paint_window.set_cursor_style(CursorStyle::IBeam, &text_hitbox);
            // The box about the symbol under the pointer shows over the pane with the focus (SPLIT-015).
            if let Some(watched_view) = &watched_view {
                watch_pointer(watched_view, &text_hitbox, paint_window);
            }
            paint_editor(bounds, &paint, thumb.is_lit(&paint, paint_window, app), paint_window, app);
            thumb.watch(&paint, paint_window);
            hint_hitboxes.paint(&paint, paint_window);
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Returns an invisible element with a tooltip over each bar in the margin that has one (COVERAGE-022). It takes no press, so the margin below it works as
/// without the bar.
fn render_bar_tooltips(model: &EditorModel, paint: &EditorPaint) -> Vec<AnyElement> {
    let geometry = &paint.geometry;
    if !geometry.has_indicator_margin() || paint.place != PaintedPlace::Own {
        return Vec::new();
    }
    let version = model.snapshot().version();
    let with_words = paint.line_bars.iter().filter_map(|bar| Some((bar, bar.tooltip.as_ref()?.text(LineIndex::new(bar.number.saturating_sub(1)), version)?)));
    with_words
        .map(|(bar, told)| {
            let selector = format!("editor-line-bar-{}", bar.number);
            let place = div().id(gpui::ElementId::Name(selector.clone().into())).debug_selector(move || selector).absolute();
            let sized = place.left(px(paint.line_bar_left())).top(px(bar.top)).w(px(paint.line_bar_width)).h(px(geometry.line_height));
            sized.tooltip(TooltipView::builder(told)).into_any_element()
        })
        .collect()
}
