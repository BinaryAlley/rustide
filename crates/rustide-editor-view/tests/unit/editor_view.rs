//! Unit tests for [`EditorView`] drawn in a headless window: the mouse, the wheel, the scroll bar, platform text input
//! and saving.

use std::{fs, path::PathBuf, sync::Arc, time::Duration};

use gpui::{
    Bounds, Context, Entity, EntityInputHandler as _, IntoElement, Modifiers, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Render,
    ScrollDelta, ScrollEvent, Styled as _, TestAppContext, TouchPhase, VisualTestContext, Window, div, point, px, size,
};
use rustide_editor::{BraceStructureProvider, DisplayRow, Selection};
use rustide_text::ByteOffset;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, DocumentView as _, Setting, SettingsRegistry, StatusMessage, to_color};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    EditorView, LanguageSupport,
    editor_geometry::EditorGeometry,
    language_support::{has_slash_line_comments, is_brace_language},
    register_language,
};

/// The text the tests show.
const SAMPLE: &str = "class Shelf\n{\n    void Fill(int count)\n    {\n        Count = count;\n    }\n}\n";

/// A window's root view that shows an editor.
struct EditorHost {
    /// The editor shown.
    editor: Entity<EditorView>,
}

impl Render for EditorHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().child(self.editor.clone())
    }
}

/// Sets up the theme and the brace structure provider, and opens `text` as a C# file in an editor, loaded.
///
/// # Errors
///
/// Returns why the file could not be written.
fn open(context: &TestAppContext, text: &str) -> Result<(Entity<EditorView>, TempDir, PathBuf), String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let path = folder.path().join("Shelf.cs");
    fs::write(&path, text).map_err(|error| error.to_string())?;
    let editor = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        register_language(
            app,
            LanguageSupport {
                can_handle: is_brace_language,
                structure_provider: Some(Arc::new(BraceStructureProvider)),
                line_comment: None,
                classifier: None,
                language_service: None,
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
        register_language(
            app,
            LanguageSupport {
                can_handle: has_slash_line_comments,
                structure_provider: None,
                line_comment: Some("//"),
                classifier: None,
                language_service: None,
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
        EditorView::open(path.clone(), app)
    });
    context.run_until_parked();
    Ok((editor, folder, path))
}

/// Shows `editor` in a new window and draws it.
fn show<'context>(context: &'context mut TestAppContext, editor: &Entity<EditorView>) -> &'context mut VisualTestContext {
    let shown = editor.clone();
    let (_, window) = context.add_window_view(|_, _| EditorHost { editor: shown });
    window.run_until_parked();
    window
}

/// Returns the window position of the middle of the character cell at `column` on `row`, as drawn.
fn cell(window: &mut VisualTestContext, editor: &Entity<EditorView>, row: usize, column: f32) -> Point<Pixels> {
    editor.read_with(window, |view, _| {
        let (Some(bounds), Some(geometry)) = (view.text_bounds.get(), view.geometry) else { return point(px(0.0), px(0.0)) };
        let x = geometry.x_of_column(column, view.scroll_left) + geometry.character_width / 4.0;
        let y = geometry.y_of_row(DisplayRow::new(row), view.scroll_top) + geometry.line_height / 2.0;
        point(bounds.origin.x + px(x), bounds.origin.y + px(y))
    })
}

/// Returns the window position at horizontal position `x` in the editor's margins, on `row`.
fn margin(window: &mut VisualTestContext, editor: &Entity<EditorView>, row: usize, x: impl Fn(&EditorGeometry) -> f32) -> Point<Pixels> {
    editor.read_with(window, |view, _| {
        let (Some(bounds), Some(geometry)) = (view.text_bounds.get(), view.geometry) else { return point(px(0.0), px(0.0)) };
        let y = geometry.y_of_row(DisplayRow::new(row), view.scroll_top) + geometry.line_height / 2.0;
        point(bounds.origin.x + px(x(&geometry)), bounds.origin.y + px(y))
    })
}

/// Returns the editor's selection as (anchor, head).
fn selection(window: &mut VisualTestContext, editor: &Entity<EditorView>) -> (usize, usize) {
    editor.read_with(window, |view, _| view.model().map_or((usize::MAX, usize::MAX), |model| (model.selection().anchor.get(), model.selection().head.get())))
}

/// Returns every selection of the editor as (anchor, head), in text order.
fn selections(window: &mut VisualTestContext, editor: &Entity<EditorView>) -> Vec<(usize, usize)> {
    editor.read_with(window, |view, _| {
        view.model().map_or_else(Vec::new, |model| model.selections().all().map(|each| (each.anchor.get(), each.head.get())).collect())
    })
}

/// Drags with the left button from `start` to `end` holding `modifiers`.
fn drag(window: &mut VisualTestContext, start: Point<Pixels>, end: Point<Pixels>, modifiers: Modifiers) {
    window.simulate_mouse_down(start, MouseButton::Left, modifiers);
    window.simulate_mouse_move(end, Some(MouseButton::Left), modifiers);
    window.simulate_mouse_up(end, MouseButton::Left, modifiers);
}

/// Presses the left button at `position` with `click_count` clicks and `modifiers`.
fn press(window: &mut VisualTestContext, position: Point<Pixels>, click_count: usize, modifiers: Modifiers) {
    window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count, first_mouse: false });
    window.simulate_mouse_up(position, MouseButton::Left, modifiers);
}

/// Turns the wheel at `position` by `lines` lines, with `modifiers`.
fn wheel(window: &mut VisualTestContext, position: Point<Pixels>, lines: Point<f32>, modifiers: Modifiers) {
    window.simulate_event(ScrollEvent { position, delta: ScrollDelta::Lines(lines), modifiers, touch_phase: TouchPhase::Moved, ..ScrollEvent::default() });
}

#[test]
fn render_when_the_file_loaded_should_record_where_the_text_is_drawn() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _) = open(&context, SAMPLE).expect("the file can be written");

    // Act
    let window = show(&mut context, &editor);

    // Assert
    let (bounds, geometry) = editor.read_with(window, |view, _| (view.text_bounds.get(), view.geometry));
    assert!(bounds.is_some_and(|area| area.size.width > px(0.0)));
    assert!(geometry.is_some_and(|layout| layout.text_left > layout.outlining_left));
}

#[test]
fn pointer_down_when_clicking_and_dragging_text_should_place_the_caret_and_select() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _) = open(&context, SAMPLE).expect("the file can be written");
    let window = show(&mut context, &editor);
    let start = cell(window, &editor, 2, 4.0);
    let end = cell(window, &editor, 4, 8.0);

    // Act
    press(window, start, 1, Modifiers::none());
    let clicked = selection(window, &editor);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::none());
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    let dragged = selection(window, &editor);
    let top_left = cell(window, &editor, 0, 2.0);
    press(window, top_left, 1, Modifiers::shift());
    let extended = selection(window, &editor);

    // Assert
    assert_eq!(clicked, (18, 18), "EDITOR-059");
    assert_eq!(dragged, (18, 53), "EDITOR-059: dragging selects");
    assert_eq!(extended, (18, 2), "EDITOR-061");
}

#[test]
fn pointer_down_when_ctrl_and_alt_are_held_should_add_and_remove_carets() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _) = open(&context, SAMPLE).expect("the file can be written");
    let window = show(&mut context, &editor);
    let row_0_column_0 = cell(window, &editor, 0, 0.0);
    let row_0_column_5 = cell(window, &editor, 0, 5.0);
    let row_2_column_4 = cell(window, &editor, 2, 4.0);
    let row_4_column_8 = cell(window, &editor, 4, 8.0);
    let control_alt = Modifiers { control: true, alt: true, ..Modifiers::default() };
    press(window, row_2_column_4, 1, Modifiers::none());

    // Act
    press(window, row_4_column_8, 1, control_alt);
    let added = selections(window, &editor);
    drag(window, row_0_column_0, row_0_column_5, control_alt);
    let dragged = selections(window, &editor);
    press(window, row_2_column_4, 1, control_alt);

    // Assert
    assert_eq!(added, [(18, 18), (53, 53)], "EDITOR-096: Ctrl+Alt+click adds a caret");
    assert_eq!(dragged, [(0, 5), (18, 18), (53, 53)], "EDITOR-096: Ctrl+Alt+drag selects with the added caret");
    assert_eq!(selections(window, &editor), [(0, 5), (53, 53)], "EDITOR-096: Ctrl+Alt+click on a caret removes it");
}

#[test]
fn pointer_down_when_alt_is_held_should_select_a_column_rectangle() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _) = open(&context, SAMPLE).expect("the file can be written");
    let window = show(&mut context, &editor);
    let row_0_column_2 = cell(window, &editor, 0, 2.0);
    let row_2_column_4 = cell(window, &editor, 2, 4.0);
    let row_4_column_8 = cell(window, &editor, 4, 8.0);
    let alt = Modifiers { alt: true, ..Modifiers::default() };

    // Act
    drag(window, row_2_column_4, row_4_column_8, alt);
    let rectangle = selections(window, &editor);
    press(window, row_0_column_2, 1, Modifiers { shift: true, ..alt });
    let extended = selections(window, &editor);

    // Assert
    assert_eq!(rectangle, [(18, 22), (43, 44), (49, 53)], "EDITOR-104: a caret on each line, short lines at their end");
    assert_eq!(extended.len(), 5, "EDITOR-104: Shift+Alt+click extends the rectangle from its anchor");
    assert_eq!(extended.first(), Some(&(4, 2)));
    assert_eq!(extended.last(), Some(&(49, 47)));
}

#[test]
fn pointer_down_when_ctrl_and_shift_are_held_should_select_a_column_rectangle_past_line_ends() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _) = open(&context, SAMPLE).expect("the file can be written");
    let window = show(&mut context, &editor);
    let start = cell(window, &editor, 0, 8.0);
    let end = cell(window, &editor, 2, 14.0);
    let control_shift = Modifiers { control: true, shift: true, ..Modifiers::default() };

    // Act
    drag(window, start, end, control_shift);

    // Assert
    let spaces: Vec<(usize, usize)> = editor.read_with(window, |view, _| {
        view.model().map_or_else(Vec::new, |model| model.selections().virtual_spaces().map(|space| (space.anchor, space.head)).collect())
    });
    assert_eq!(selections(window, &editor), [(8, 11), (13, 13), (22, 28)], "EDITOR-104: Ctrl+Shift+drag selects a rectangle");
    assert_eq!(spaces, [(0, 3), (7, 13), (0, 0)], "EDITOR-116: the shorter lines reach past their ends");
}

#[test]
fn pointer_down_when_clicking_twice_or_three_times_should_select_a_word_or_a_line() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _) = open(&context, SAMPLE).expect("the file can be written");
    let window = show(&mut context, &editor);
    let inside_fill = cell(window, &editor, 2, 10.0);

    // Act
    press(window, inside_fill, 2, Modifiers::none());
    let word = selection(window, &editor);
    press(window, inside_fill, 3, Modifiers::none());
    let line = selection(window, &editor);

    // Assert
    assert_eq!(word, (23, 27), "EDITOR-060");
    assert_eq!(line, (14, 39));
}

#[test]
fn pointer_down_when_clicking_or_dragging_in_the_selection_margin_should_select_lines() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _) = open(&context, SAMPLE).expect("the file can be written");
    let window = show(&mut context, &editor);
    let first = margin(window, &editor, 1, |geometry| geometry.line_numbers_right + 2.0);
    let third = margin(window, &editor, 3, |geometry| geometry.line_numbers_right + 2.0);

    // Act
    window.simulate_mouse_down(first, MouseButton::Left, Modifiers::none());
    let one_line = selection(window, &editor);
    window.simulate_mouse_move(third, Some(MouseButton::Left), Modifiers::none());
    window.simulate_mouse_up(third, MouseButton::Left, Modifiers::none());
    let three_lines = selection(window, &editor);
    window.simulate_mouse_down(first, MouseButton::Left, Modifiers::none());
    let first_cell = cell(window, &editor, 0, 0.0);
    window.simulate_mouse_move(first_cell, Some(MouseButton::Left), Modifiers::none());
    let upward = selection(window, &editor);

    // Assert
    assert_eq!(one_line, (12, 14), "EDITOR-062");
    assert_eq!(three_lines, (12, 45), "EDITOR-009");
    assert_eq!(upward, (14, 0));
}

#[test]
fn pointer_down_when_clicking_a_glyph_should_collapse_and_expand_its_region() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _) = open(&context, SAMPLE).expect("the file can be written");
    let window = show(&mut context, &editor);
    let glyph = margin(window, &editor, 2, |geometry| geometry.outlining_center);
    let no_glyph = margin(window, &editor, 4, |geometry| geometry.outlining_center);
    let rows = |visual: &mut VisualTestContext| editor.read_with(visual, |view, _| view.model().map(|model| model.outlining().display_map().row_count()));

    // Act
    press(window, glyph, 1, Modifiers::none());
    let collapsed = rows(window);
    press(window, no_glyph, 1, Modifiers::none());
    let unchanged = rows(window);
    press(window, glyph, 1, Modifiers::none());

    // Assert
    assert_eq!(collapsed, Some(5), "EDITOR-014");
    assert_eq!(unchanged, Some(5), "a click where no region starts does nothing");
    assert_eq!(rows(window), Some(8));
}

#[test]
fn wheel_when_turned_should_scroll_and_with_ctrl_zoom() {
    // Arrange
    let mut context = TestAppContext::single();
    let text = "line\n".repeat(400);
    let (editor, _folder, _) = open(&context, &text).expect("the file can be written");
    let window = show(&mut context, &editor);
    let inside = cell(window, &editor, 3, 2.0);
    let scroll = |visual: &mut VisualTestContext| editor.read_with(visual, |view, _| (view.scroll_top, view.scroll_left));
    let zoom = |visual: &mut VisualTestContext| editor.read_with(visual, |view, _| view.model().map(|model| model.zoom().get()));

    // Act
    wheel(window, inside, point(0.0, -5.0), Modifiers::none());
    let scrolled_down = scroll(window);
    wheel(window, inside, point(0.0, -2.0), Modifiers::shift());
    let scrolled_right = scroll(window);
    wheel(window, inside, point(0.0, 3.0), Modifiers::control());
    let zoomed_in = zoom(window);
    wheel(window, inside, point(0.0, 3.0), Modifiers::control());
    wheel(window, inside, point(0.0, -3.0), Modifiers::control());
    wheel(window, inside, point(0.0, -3.0), Modifiers::control());

    // Assert
    assert!(scrolled_down.0 > 0.0, "EDITOR-040");
    assert!(scrolled_right.1 > 0.0, "EDITOR-040: Shift scrolls sideways");
    assert_eq!(zoomed_in, Some(110), "EDITOR-044: a notch is 10 points, however many lines it scrolls");
    assert_eq!(zoom(window), Some(100));
}

#[test]
fn scroll_bar_when_pressed_or_dragged_should_scroll_the_view() {
    // Arrange
    let mut context = TestAppContext::single();
    let text = "line\n".repeat(2_000);
    let (editor, _folder, _) = open(&context, &text).expect("the file can be written");
    let window = show(&mut context, &editor);
    let bar = editor.read_with(window, |view, _| view.text_bounds.get().map(|bounds| (bounds.right() + px(5.0), bounds.origin.y, bounds.bottom())));
    let (bar_x, top, bottom) = bar.expect("the editor was drawn");
    let scroll_top = |visual: &mut VisualTestContext| editor.read_with(visual, |view, _| view.scroll_top);

    // Act
    press(window, point(bar_x, bottom - px(5.0)), 1, Modifiers::none());
    let paged = scroll_top(window);
    let thumb = point(bar_x, top + px(1.0) + (bottom - top) * (paged / 2_000.0));
    window.simulate_mouse_down(thumb, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(point(bar_x, bottom), Some(MouseButton::Left), Modifiers::none());
    window.simulate_mouse_up(point(bar_x, bottom), MouseButton::Left, Modifiers::none());

    // Assert
    assert!(paged > 0.0, "a press below the thumb pages down");
    assert!(scroll_top(window) > paged, "dragging the thumb to the bottom scrolls to the end");
}

#[test]
fn text_input_when_typing_and_composing_should_edit_the_text() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _) = open(&context, "ab\n").expect("the file can be written");
    let window = show(&mut context, &editor);
    let after_a = cell(window, &editor, 0, 1.0);
    press(window, after_a, 1, Modifiers::none());

    // Act
    window.simulate_input("x");
    let composed = editor.update_in(window, |view, view_window, view_context| {
        view.replace_and_mark_text_in_range(None, "ka", Some(1..2), view_window, view_context);
        let marked = view.marked_text_range(view_window, view_context);
        view.replace_text_in_range(None, "K", view_window, view_context);
        marked
    });
    let (text, range, selected, index, bounds) = editor.update_in(window, |view, view_window, view_context| {
        let mut adjusted = None;
        let text = view.text_for_range(0..3, &mut adjusted, view_window, view_context);
        let selected = view.selected_text_range(false, view_window, view_context).map(|selection| selection.range);
        let bounds = view.bounds_for_range(0..1, Bounds::default(), view_window, view_context);
        (text, adjusted, selected, view.character_index_for_point(point(px(-100.0), px(-100.0)), view_window, view_context), bounds)
    });
    editor.update_in(window, EditorView::unmark_text);

    // Assert
    assert_eq!(composed, Some(2..4), "the composed text stays marked");
    assert_eq!(text.as_deref(), Some("axK"), "EDITOR-064");
    assert_eq!(range, Some(0..3));
    assert_eq!(selected, Some(3..3));
    assert_eq!(index, Some(0), "a point above and left of the text gives its start");
    assert!(bounds.is_some_and(|cell_bounds| cell_bounds.size.height > px(0.0)));
}

#[test]
fn zoom_box_when_its_arrow_is_pressed_should_open_the_zoom_list() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _) = open(&context, SAMPLE).expect("the file can be written");
    let window = show(&mut context, &editor);
    let zoom_box = window.debug_bounds("editor-zoom-box").expect("the bottom bar shows the zoom box");
    let arrow = point(zoom_box.right() - px(4.0), zoom_box.center().y);

    // Act
    press(window, arrow, 1, Modifiers::none());

    // Assert
    assert!(editor.read_with(window, |view, _| view.zoom_menu.is_some()), "EDITOR-042");
}

#[test]
fn zoom_box_when_a_zoom_is_typed_should_apply_it_on_enter_and_refuse_other_text() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _) = open(&context, SAMPLE).expect("the file can be written");
    let window = show(&mut context, &editor);
    let zoom_box = window.debug_bounds("editor-zoom-box").expect("the bottom bar shows the zoom box");
    let text_part = point(zoom_box.left() + px(6.0), zoom_box.center().y);
    let zoom = |visual: &mut VisualTestContext| editor.read_with(visual, |view, _| view.model().map(|model| model.zoom().get()));
    let shown = |visual: &mut VisualTestContext| editor.read_with(visual, |view, view_context| view.zoom_field.0.read(view_context).text().to_owned());
    let in_text = cell(window, &editor, 0, 1.0);
    press(window, in_text, 1, Modifiers::none());

    // Act
    press(window, text_part, 1, Modifiers::none());
    window.simulate_input("135%");
    window.simulate_keystrokes("enter");
    let applied = (zoom(window), shown(window));
    let editor_focus = editor.read_with(window, |view, _| view.focus_handle.clone());
    let focus_returned = window.update(|focused_window, _| editor_focus.is_focused(focused_window));
    press(window, text_part, 1, Modifiers::none());
    window.simulate_input("500");
    window.simulate_keystrokes("enter");
    let refused = (zoom(window), shown(window));
    press(window, text_part, 1, Modifiers::none());
    window.simulate_input("80");
    window.simulate_keystrokes("escape");

    // Assert
    assert_eq!(applied, (Some(135), "135 %".to_owned()), "EDITOR-042: a typed zoom applies on Enter");
    assert!(focus_returned, "EDITOR-042: Enter gives the focus back to the text");
    assert_eq!(refused, (Some(135), "135 %".to_owned()), "EDITOR-042: a zoom outside 20 to 400 leaves the zoom alone");
    assert_eq!((zoom(window), shown(window)), (Some(135), "135 %".to_owned()), "EDITOR-042: Esc puts the zoom back");
}

#[test]
fn save_when_edited_should_write_the_file_and_clear_the_marker() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, path) = open(&context, "old").expect("the file can be written");
    let window = show(&mut context, &editor);
    let start = cell(window, &editor, 0, 0.0);
    press(window, start, 1, Modifiers::none());
    window.simulate_input("new ");
    let dirty = editor.read_with(window, |view, _| view.is_dirty());

    // Act
    let saving = editor.update(window, EditorView::save);
    window.run_until_parked();

    // Assert
    assert!(dirty);
    assert!(editor.read_with(window, |view, _| !view.is_dirty()));
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("new old"), "EDITOR-080");
    drop(saving);
    assert_eq!(editor.read_with(window, |view, _| view.title()).as_ref(), "Shelf.cs");
}

#[test]
fn render_when_the_file_cannot_be_read_should_show_why() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, folder, _) = open(&context, "").expect("the file can be written");
    let missing = context.update(|app| EditorView::open(folder.path().join("missing.cs"), app));
    context.run_until_parked();

    // Act
    let window = show(&mut context, &missing);

    // Assert
    assert!(missing.read_with(window, |view, _| view.load_error().is_some()));
    assert!(editor.read_with(window, |view, _| view.model().is_some()));
    let saving = missing.update(window, EditorView::save);
    drop(saving);
}

#[test]
fn is_loading_when_the_file_was_read_or_could_not_be_should_end() {
    // Arrange
    let context = TestAppContext::single();
    let (_, folder, path) = open(&context, SAMPLE).expect("the file can be written");

    for opened_path in [path, folder.path().join("missing.cs")] {
        // Act
        let editor = context.update(|app| EditorView::open(opened_path.clone(), app));
        let before = context.read(|app| editor.read(app).is_loading());
        context.run_until_parked();
        let after = context.read(|app| editor.read(app).is_loading());

        // Assert
        assert_eq!((before, after), (true, false), "{}", opened_path.display());
    }
}

#[test]
fn restart_caret_blink_when_time_passes_should_hide_and_show_the_caret_in_turn() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _) = open(&context, SAMPLE).expect("the file can be written");
    let window = show(&mut context, &editor);
    let start = cell(window, &editor, 0, 0.0);
    press(window, start, 1, Modifiers::none());
    let visible = |visual: &mut VisualTestContext| editor.read_with(visual, |view, _| view.caret_blink.is_visible());
    let after_click = visible(window);

    // Act
    window.executor().advance_clock(Duration::from_millis(600));
    window.run_until_parked();
    let after_one_interval = visible(window);
    window.executor().advance_clock(Duration::from_millis(600));
    window.run_until_parked();

    // Assert
    assert!(after_click, "EDITOR-031: a click shows the caret at once");
    assert!(!after_one_interval, "EDITOR-031: the caret blinks");
    assert!(visible(window));
}

#[test]
fn follow_focus_when_the_focus_leaves_should_stop_blinking() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _) = open(&context, SAMPLE).expect("the file can be written");
    let window = show(&mut context, &editor);
    editor.update(window, EditorView::restart_caret_blink);

    // Act
    editor.update(window, |view, view_context| view.follow_focus(false, view_context));
    window.executor().advance_clock(Duration::from_millis(600));
    window.run_until_parked();

    // Assert
    assert!(editor.read_with(window, |view, _| view.caret_blink.is_visible()), "an editor without the focus does not blink");
}

/// Where the horizontal scroll bar can be (EDITOR-039).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BarPlace {
    /// Inside the bottom bar.
    InBottomBar,
    /// In a row of its own above the bottom bar.
    AboveBottomBar,
    /// Neither, or not drawn at all, which is wrong.
    Elsewhere,
}

/// Gives the setting of EDITOR-039 the value `value`, as the user chose it, and draws the window again.
fn choose_bar_location(window: &mut VisualTestContext, value: Value) {
    let setting = Setting { name: "editor.horizontal-scroll-bar-location", default: Value::Null, description: "" };
    window.update(|_, app| SettingsRegistry::set(app, &setting, value));
    window.run_until_parked();
}

/// Makes the window `width` wide and draws it.
fn resize(window: &VisualTestContext, width: f32) {
    window.simulate_resize(size(px(width), px(400.0)));
    window.run_until_parked();
}

/// Returns where the horizontal scroll bar and the bottom bar are drawn, if both are.
fn bars(window: &mut VisualTestContext) -> Option<(Bounds<Pixels>, Bounds<Pixels>)> {
    Some((window.debug_bounds("editor-horizontal-scroll-bar")?, window.debug_bounds("editor-bottom-bar")?))
}

/// Returns which place the horizontal scroll bar is in.
fn bar_place(window: &mut VisualTestContext) -> BarPlace {
    let Some((scroll_bar, bottom_bar)) = bars(window) else { return BarPlace::Elsewhere };
    if scroll_bar.top() >= bottom_bar.top() && scroll_bar.bottom() <= bottom_bar.bottom() {
        BarPlace::InBottomBar
    } else if scroll_bar.bottom() <= bottom_bar.top() {
        BarPlace::AboveBottomBar
    } else {
        BarPlace::Elsewhere
    }
}

/// Returns a text of 2,000 lines, of which the last is long.
fn long_text() -> String {
    format!("{}{}\n", "int count;\n".repeat(1_999), "x".repeat(1_500))
}

/// Covers EDITOR-039 with the default: the bar is in the bottom bar with room for it, and moves above it exactly once as the window gets narrower.
#[test]
fn render_when_the_window_gets_narrower_should_move_the_horizontal_scroll_bar_above_the_bottom_bar_once() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _path) = open(&context, SAMPLE).expect("the file can be written");
    let window = show(&mut context, &editor);
    let widths = (10_u16..=120).rev().map(|tens| f32::from(tens) * 10.0);

    // Act
    let mut seen = Vec::new();
    for width in widths {
        resize(window, width);
        let place = bar_place(window);
        let own_width = bars(window).map_or(0.0, |(scroll_bar, _)| f32::from(scroll_bar.size.width));
        choose_bar_location(window, json!("in-bottom-bar"));
        let room = bars(window).map_or(0.0, |(scroll_bar, _)| f32::from(scroll_bar.size.width));
        choose_bar_location(window, json!("adjust"));
        seen.push((width, place, own_width, room));
    }

    // Assert
    let changes = seen.windows(2).filter(|pair| pair[0].1 != pair[1].1).count();
    assert_eq!(seen.first().map(|first| first.1), Some(BarPlace::InBottomBar), "a wide window: {:?}", seen.first());
    assert_eq!(seen.last().map(|last| last.1), Some(BarPlace::AboveBottomBar), "a narrow window: {:?}", seen.last());
    assert_eq!(changes, 1, "the bar moves once: {seen:?}");
    for (width, place, own_width, room) in seen {
        match place {
            BarPlace::InBottomBar => assert!(own_width >= 120.0, "in the bottom bar it has at least 120 px, not {own_width}, in a window of {width} px"),
            BarPlace::AboveBottomBar => assert!(room < 300.0, "in a window of {width} px the bottom bar has {room} px of room, which is plenty"),
            BarPlace::Elsewhere => panic!("the bar is in neither place in a window of {width} px"),
        }
    }
}

/// Covers EDITOR-039: only the width decides, so the bar stays where it is while the user types, scrolls and moves the caret.
#[test]
fn render_when_the_caret_and_the_text_change_should_leave_the_horizontal_scroll_bar_in_its_place() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _path) = open(&context, &long_text()).expect("the file can be written");
    let window = show(&mut context, &editor);
    let mut place_at = |width: u16| {
        resize(window, f32::from(width));
        bar_place(window)
    };
    let narrowest = (100_u16..=1_200).step_by(5).find(|width| place_at(*width) == BarPlace::InBottomBar).expect("some window is wide enough");
    let end = long_text().trim_end().len();

    for (width, expected) in [(narrowest, BarPlace::InBottomBar), (narrowest - 5, BarPlace::AboveBottomBar)] {
        resize(window, f32::from(width));

        // Act
        let mut places = vec![("at the start", bar_place(window))];
        editor.update_in(window, |view, editor_window, view_context| view.replace_text_in_range(None, "a", editor_window, view_context));
        window.run_until_parked();
        places.push(("after typing", bar_place(window)));
        let middle = cell(window, &editor, 0, 1.0);
        for lines in [point(0.0, -1_990.0), point(-900.0, 0.0)] {
            wheel(window, middle, lines, Modifiers::none());
            window.run_until_parked();
            places.push(("after scrolling", bar_place(window)));
        }
        editor.update_in(window, |view, _, view_context| {
            if let Ok(model) = view.model_mut() {
                model.set_selection(Selection::caret(ByteOffset::new(end)));
            }
            view_context.notify();
        });
        window.run_until_parked();
        let caret = selection(window, &editor).1;
        places.push(("with the caret at the end of the last line", bar_place(window)));

        // Assert
        assert_eq!(caret, end, "the caret is in the last line");
        for (case, place) in places {
            assert_eq!(place, expected, "{case}, in a window of {width} px");
        }
    }
}

/// Covers EDITOR-039: above the bottom bar, the scroll bar has a row across the text area, as tall as the bottom bar, whose height comes from the text area,
/// and the first visible line stays the first; the setting takes effect at once.
#[test]
fn render_when_the_horizontal_scroll_bar_goes_above_should_give_it_a_row_and_keep_the_first_line() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _path) = open(&context, &long_text()).expect("the file can be written");
    let window = show(&mut context, &editor);
    resize(window, 1_200.0);
    let middle = cell(window, &editor, 0, 1.0);
    wheel(window, middle, point(0.0, -30.0), Modifiers::none());
    window.run_until_parked();
    let look = |shown: &mut VisualTestContext| editor.read_with(shown, |view, _| (view.text_bounds.get().unwrap_or_default(), view.scroll_top));
    let (text_before, top_before) = look(window);
    let place_before = bar_place(window);

    // Act
    choose_bar_location(window, json!("above-bottom-bar"));

    // Assert
    let (scroll_bar, bottom_bar) = bars(window).expect("both bars are drawn");
    let (text_after, top_after) = look(window);
    let is_close = |left: Pixels, right: Pixels| (left - right).abs() < px(1.0);
    assert_eq!(place_before, BarPlace::InBottomBar);
    assert_eq!(bar_place(window), BarPlace::AboveBottomBar);
    assert!(top_before > 0.0 && (top_after - top_before).abs() < f32::EPSILON, "the first visible line stays: {top_before}, then {top_after}");
    assert!(is_close(scroll_bar.size.height, bottom_bar.size.height), "as tall as the bottom bar: {scroll_bar:?}, {bottom_bar:?}");
    assert!(is_close(scroll_bar.bottom(), bottom_bar.top()) && is_close(scroll_bar.top(), text_after.bottom()), "between the text and the bottom bar");
    assert!(scroll_bar.left() <= text_after.left() && scroll_bar.right() >= text_after.right(), "across the text area: {scroll_bar:?}, {text_after:?}");
    assert!(is_close(text_before.size.height - text_after.size.height, scroll_bar.size.height), "its height comes from the text area");
    choose_bar_location(window, json!("in-bottom-bar"));
    assert_eq!((bar_place(window), look(window)), (BarPlace::InBottomBar, (text_before, top_before)), "back in the bottom bar at once");
}

/// Covers EDITOR-039: each choice in a wide and a narrow window; what is no choice is as if the user had chosen nothing.
#[test]
fn render_when_the_setting_says_where_the_horizontal_scroll_bar_is_should_put_it_there() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _path) = open(&context, SAMPLE).expect("the file can be written");
    let window = show(&mut context, &editor);
    let (inside, above) = (BarPlace::InBottomBar, BarPlace::AboveBottomBar);
    let cases = [
        (json!("above-bottom-bar"), (above, above)),
        (json!("in-bottom-bar"), (inside, inside)),
        (json!("adjust"), (inside, above)),
        (json!("above"), (inside, above)),
        (json!("In-Bottom-Bar"), (inside, above)),
        (json!(1), (inside, above)),
        (Value::Null, (inside, above)),
    ];

    for (value, expected) in cases {
        // Act
        choose_bar_location(window, value.clone());
        let places = [1_200.0, 150.0].map(|width| {
            resize(window, width);
            bar_place(window)
        });

        // Assert
        assert_eq!((places[0], places[1]), expected, "{value}: wide, then narrow");
    }
}

/// Covers EDITOR-039: the thumb is painted inside the bar, wherever the bar is.
#[test]
fn render_when_the_horizontal_scroll_bar_moves_should_paint_its_thumb_inside_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, _path) = open(&context, SAMPLE).expect("the file can be written");
    let window = show(&mut context, &editor);
    resize(window, 1_200.0);

    for value in ["in-bottom-bar", "above-bottom-bar"] {
        // Act
        choose_bar_location(window, json!(value));

        // Assert
        let (scroll_bar, _) = bars(window).expect("both bars are drawn");
        let thumb_color = to_color(Theme::dark().colors.scroll_bar_thumb);
        let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
        let area = scroll_bar.scale(scale_factor);
        let thumbs = quads.iter().filter(|quad| quad.background.as_solid() == Some(thumb_color) && area.contains(&quad.bounds.center()));
        let widths: Vec<f32> = thumbs.map(|quad| quad.bounds.size.width.as_f32()).collect();
        assert_eq!(widths.len(), 1, "{value}: one thumb: {widths:?}");
        assert!(widths.iter().all(|width| *width > 0.0 && *width <= area.size.width.as_f32()), "{value}: no wider than the bar: {widths:?}");
    }
}
