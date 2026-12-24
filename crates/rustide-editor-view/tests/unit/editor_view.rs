//! Unit tests for [`EditorView`] drawn in a headless window: the mouse, the wheel, the scroll bar, platform text input
//! and saving.

use std::{fs, ops::Range, path::PathBuf, sync::Arc, time::Duration};

use gpui::{
    Bounds, Context, Entity, EntityInputHandler as _, IntoElement, Modifiers, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Render,
    ScaledPixels, ScrollDelta, ScrollEvent, Styled as _, TestAppContext, TestDispatcher, TouchPhase, VisualTestContext, Window, div, point, px, size,
};
use rustide_editor::{BraceStructureProvider, DisplayRow, EditorModel, Selection};
use rustide_text::ByteOffset;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, DocumentView as _, Setting, SettingsRegistry, StatusMessage, UndoDirection, to_color};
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
    let arrow = window.debug_bounds("editor-scroll-arrow-up").expect("the arrow is drawn").size.height;
    let scroll_top = |visual: &mut VisualTestContext| editor.read_with(visual, |view, _| view.scroll_top);

    // Act
    press(window, point(bar_x, bottom - arrow - px(5.0)), 1, Modifiers::none());
    let paged = scroll_top(window);
    let thumb = point(bar_x, top + arrow + px(1.0) + (bottom - top - arrow * 2.0) * (paged / 2_000.0));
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

/// Covers EDITOR-080 and FILECMD-037: a save that starts while an earlier one is still under way is the last one to reach the disk, however the threads run.
#[test]
fn save_when_an_earlier_save_is_under_way_should_leave_the_newest_text_in_the_file() {
    for seed in 0..20 {
        // Arrange
        let mut context = TestAppContext::build(TestDispatcher::new(seed), None);
        let (editor, _folder, path) = open(&context, "old").expect("the file can be written");
        let window = show(&mut context, &editor);

        // Act
        let saves = ["first ", "second "].map(|typed| {
            editor.update_in(window, |view, its_window, view_context| {
                view.replace_text_in_range(None, typed, its_window, view_context);
                view.save(view_context)
            })
        });
        window.run_until_parked();

        // Assert
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("first second old"), "seed {seed}");
        assert!(editor.read_with(window, |view, _| !view.is_dirty()), "seed {seed}");
        drop(saves);
    }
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
    let (editor, _folder, _path) = open(&context, &long_text()).expect("the file can be written");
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
    let (editor, _folder, _path) = open(&context, &long_text()).expect("the file can be written");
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
    let (editor, _folder, _path) = open(&context, &long_text()).expect("the file can be written");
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

/// Opens `text` in an editor and shows it in a window 1,200 px wide.
///
/// # Errors
///
/// Returns why the file could not be written.
fn shown_wide<'context>(context: &'context mut TestAppContext, text: &str) -> Result<(Entity<EditorView>, TempDir, &'context mut VisualTestContext), String> {
    let (editor, folder, _path) = open(context, text)?;
    let window = show(context, &editor);
    resize(window, 1_200.0);
    Ok((editor, folder, window))
}

/// Returns the thumb painted in the horizontal scroll bar, or `None` when the bar is not shown.
fn painted_thumb(window: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    let scroll_bar = window.debug_bounds("editor-horizontal-scroll-bar")?;
    let thumb_color = to_color(Theme::dark().colors.scroll_bar_thumb);
    let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let area = scroll_bar.scale(scale_factor);
    let thumb = quads.iter().find(|quad| quad.background.as_solid() == Some(thumb_color) && area.contains(&quad.bounds.center()))?;
    Some(thumb.bounds.map(|length| px(length.as_f32() / scale_factor)))
}

/// Returns which share of the horizontal scroll bar its thumb takes, or `None` when the bar is not shown. The width alone says less, as the bar in the bottom
/// bar gets narrower when the caret position beside it gets longer.
fn thumb_share(window: &mut VisualTestContext) -> Option<f32> {
    let thumb = painted_thumb(window)?;
    Some(thumb.size.width / window.debug_bounds("editor-horizontal-scroll-track")?.size.width)
}

/// Returns how many whole columns of text fit beside the margins.
fn columns_that_fit(window: &mut VisualTestContext, editor: &Entity<EditorView>) -> usize {
    let area = |view: &EditorView| Some(view.geometry?.columns_in(f32::from(view.text_bounds.get()?.size.width)));
    editor.read_with(window, |view, _| area(view)).unwrap_or_default()
}

/// Changes the model of `editor` by `change`, without scrolling to the caret, and draws the window again.
fn change_model(window: &mut VisualTestContext, editor: &Entity<EditorView>, change: impl FnOnce(&mut EditorModel)) {
    editor.update(window, |view, view_context| {
        if let Ok(model) = view.model_mut() {
            change(model);
        }
        view_context.notify();
    });
    window.run_until_parked();
}

/// Scrolls to the start of the text.
fn scroll_to_the_start(window: &mut VisualTestContext, editor: &Entity<EditorView>) {
    editor.update(window, |view, view_context| {
        view.scroll_to(0.0, 0.0);
        view_context.notify();
    });
    window.run_until_parked();
}

/// Replaces the bytes `range` of a text of plain letters by `text`, as typing does, and scrolls to the start of the text.
fn replace(window: &mut VisualTestContext, editor: &Entity<EditorView>, range: Range<usize>, text: &str) {
    editor.update_in(window, |view, editor_window, view_context| view.replace_text_in_range(Some(range), text, editor_window, view_context));
    window.run_until_parked();
    scroll_to_the_start(window, editor);
}

/// Returns a text of `line_count` short lines.
fn short_lines(line_count: usize) -> String {
    "int count;\n".repeat(line_count)
}

/// What is drawn under the text.
#[derive(Debug, Default)]
struct UnderTheText {
    /// Where the horizontal scroll bar is, or `None` when it is not drawn.
    place: Option<BarPlace>,
    /// The bottom bar.
    bottom_bar: Bounds<Pixels>,
    /// The boxes in the bottom bar other than the thumb.
    boxes: Vec<Bounds<ScaledPixels>>,
    /// Where the text area ends.
    text_end: Pixels,
}

/// Returns what is under `text` in a window `width` wide whose setting of EDITOR-039 is `location`.
///
/// # Errors
///
/// Returns why the file could not be written.
fn under_the_text(text: &str, location: &str, width: f32) -> Result<UnderTheText, String> {
    let mut context = TestAppContext::single();
    let (editor, _folder, window) = shown_wide(&mut context, text)?;
    choose_bar_location(window, json!(location));
    resize(window, width);
    let place = window.debug_bounds("editor-horizontal-scroll-bar").map(|_| bar_place(window));
    let bottom_bar = window.debug_bounds("editor-bottom-bar").unwrap_or_default();
    let thumb_color = to_color(Theme::dark().colors.scroll_bar_thumb);
    let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let area = bottom_bar.scale(scale_factor);
    let boxes = quads.iter().filter(|quad| area.contains(&quad.bounds.center()) && quad.background.as_solid() != Some(thumb_color));
    let text_end = editor.read_with(window, |view, _| view.text_bounds.get().unwrap_or_default().bottom());
    Ok(UnderTheText { place, bottom_bar, boxes: boxes.map(|quad| quad.bounds).collect(), text_end })
}

/// Covers EDITOR-136 and EDITOR-039: while the whole text fits, no choice draws a bar or a row for it, in a wide and in a narrow window, and nothing else in
/// the bottom bar is anywhere else than with a bar.
#[test]
fn render_when_the_whole_text_fits_should_leave_the_place_of_the_horizontal_scroll_bar_empty() {
    let (inside, above) = (Some(BarPlace::InBottomBar), Some(BarPlace::AboveBottomBar));
    let cases = [
        ("in-bottom-bar", 1_200.0, inside),
        ("in-bottom-bar", 300.0, inside),
        ("above-bottom-bar", 1_200.0, above),
        ("above-bottom-bar", 300.0, above),
        ("adjust", 1_200.0, inside),
        ("adjust", 300.0, above),
    ];
    for (location, width, expected) in cases {
        // Act
        let fitting = under_the_text("one\ntwo\n", location, width).expect("the file can be written");
        let wide = under_the_text(&format!("one\ntwo\n{}", "x".repeat(1_500)), location, width).expect("the file can be written");

        // Assert
        let case = format!("{location} in a window of {width} px");
        assert_eq!((fitting.place, wide.place), (None, expected), "{case}: with a short text, then with a wide one");
        assert!(fitting.boxes.len() > 2, "{case}: the bottom bar is not drawn: {fitting:?}");
        assert_eq!((fitting.boxes, fitting.bottom_bar), (wide.boxes, wide.bottom_bar), "{case}: what is in the bottom bar");
        assert!((fitting.text_end - fitting.bottom_bar.top()).abs() < px(1.0), "{case}: the text goes down to the bottom bar");
    }
}

/// Covers EDITOR-136: the bar shows from the first column on that has no room, also where a tab takes it there.
#[test]
fn render_when_the_widest_line_reaches_the_edge_should_show_the_horizontal_scroll_bar_from_there_on() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, window) = shown_wide(&mut context, "ab\n").expect("the file can be written");
    let columns = columns_that_fit(window, &editor);
    let cases = [
        ("as wide as the text area", "x".repeat(columns), false),
        ("a column wider", "x".repeat(columns + 1), true),
        ("tabs that fit", "\t".repeat(columns / 4), false),
        ("a tab too many", "\t".repeat(columns / 4 + 1), true),
        ("as many letters", "x".repeat(columns / 4 + 1), false),
    ];
    let mut length = 2;

    for (case, line, is_shown) in cases {
        // Act
        replace(window, &editor, 0..length, &line);
        length = line.len();

        // Assert
        assert_eq!(painted_thumb(window).is_some(), is_shown, "{case}, with room for {columns} columns");
    }
}

/// Covers EDITOR-136: in a narrower window the bar comes once the text does not fit, with a thumb that shows how much of it does, and it goes when the window
/// has room again.
#[test]
fn render_when_the_window_changes_its_width_should_show_the_horizontal_scroll_bar_while_the_text_does_not_fit() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, window) = shown_wide(&mut context, "ab\n").expect("the file can be written");
    let columns = columns_that_fit(window, &editor);
    replace(window, &editor, 0..2, &"x".repeat(columns - 10));
    let mut shares = Vec::new();

    // Act
    for width in [1_200.0, 900.0, 600.0, 1_200.0] {
        resize(window, width);
        shares.push(thumb_share(window));
    }

    // Assert
    let [None, Some(narrower), Some(narrowest), None] = shares[..] else { panic!("only the two narrow windows have a bar: {shares:?}") };
    assert!(narrowest < narrower, "the narrower the window, the less of the line shows: {shares:?}");
}

/// Covers EDITOR-136 and EDITOR-043: what fits depends on the zoom.
#[test]
fn render_when_zoomed_in_should_show_the_horizontal_scroll_bar_once_the_text_does_not_fit() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, window) = shown_wide(&mut context, "ab\n").expect("the file can be written");
    let columns = columns_that_fit(window, &editor);
    replace(window, &editor, 0..2, &"x".repeat(columns * 3 / 4));
    let middle = cell(window, &editor, 0, 1.0);
    let control = Modifiers { control: true, ..Modifiers::default() };
    let mut seen = vec![painted_thumb(window).is_some()];

    // Act
    for lines in [1.0, -1.0] {
        for _ in 0..10 {
            wheel(window, middle, point(0.0, lines), control);
        }
        window.run_until_parked();
        seen.push(painted_thumb(window).is_some());
    }

    // Assert
    assert_eq!(seen, [false, true, false], "at 100%, at 200% and at 100% again");
}

/// Covers EDITOR-136: the bar goes by the widest line of the whole text, so going up and down changes neither the bar nor its thumb, which can be found by
/// `editor-horizontal-scroll-thumb`.
#[test]
fn render_when_scrolled_up_and_down_should_keep_the_horizontal_scroll_bar_and_its_thumb() {
    // Arrange
    let mut context = TestAppContext::single();
    let text = format!("{}{}\n{}", short_lines(100), "x".repeat(600), short_lines(100));
    let (editor, _folder, window) = shown_wide(&mut context, &text).expect("the file can be written");
    let middle = cell(window, &editor, 0, 1.0);
    let bar = window.debug_bounds("editor-horizontal-scroll-bar");
    let first = painted_thumb(window).expect("the bar is shown, though the widest line is far down");
    let named = window.debug_bounds("editor-horizontal-scroll-thumb");
    let mut seen = Vec::new();

    // Act
    for lines in [-20.0_f32; 12].into_iter().chain([25.0; 12]) {
        wheel(window, middle, point(0.0, lines), Modifiers::none());
        window.run_until_parked();
        let top = editor.read_with(window, |view, _| view.scroll_top);
        seen.push((top, window.debug_bounds("editor-horizontal-scroll-bar"), painted_thumb(window)));
    }

    // Assert
    for (top, shown_bar, thumb) in seen {
        assert_eq!((shown_bar, thumb), (bar, Some(first)), "with the row {top} at the top");
    }
    assert!(bar.is_some_and(|area| first.size.width < area.size.width), "the thumb is smaller than the bar: {first:?} in {bar:?}");
    assert!(named.is_some_and(|thumb| (thumb.size.width - first.size.width).abs() < px(1.0)), "the thumb can be found: {named:?}, painted {first:?}");
}

/// Covers EDITOR-136: the bar follows every edit, also one far from what is on the screen: the widest line gets shorter, is deleted, and comes back.
#[test]
fn render_when_the_widest_line_changes_should_make_the_thumb_follow() {
    // Arrange
    let mut context = TestAppContext::single();
    let wide = "x".repeat(900);
    let start = short_lines(100).len();
    let text = format!("{}{wide}\n{}", short_lines(100), short_lines(100));
    let (editor, _folder, window) = shown_wide(&mut context, &text).expect("the file can be written");
    let take = |shown: &mut VisualTestContext, direction: UndoDirection| {
        let taken = editor.update(shown, |view, view_context| view.take_steps(direction, 1, view_context));
        shown.run_until_parked();
        scroll_to_the_start(shown, &editor);
        taken
    };

    // Act
    let opened = thumb_share(window);
    replace(window, &editor, start..start + 450, "");
    let shorter = thumb_share(window);
    take(window, UndoDirection::Undo).expect("there is a step to undo");
    let undone = thumb_share(window);
    replace(window, &editor, start..start + wide.len() + 1, "");
    let deleted = thumb_share(window);
    take(window, UndoDirection::Undo).expect("there is a step to undo");
    let back = thumb_share(window);
    take(window, UndoDirection::Redo).expect("there is a step to redo");
    let deleted_again = thumb_share(window);
    replace(window, &editor, 0..0, "a");
    let after_typing = thumb_share(window);
    replace(window, &editor, 0..1, &wide);
    let written_elsewhere = thumb_share(window);

    // Assert
    let first = opened.expect("the widest line does not fit");
    assert_eq!((deleted, deleted_again, after_typing), (None, None, None), "without the line all fits");
    assert!(shorter.is_some_and(|share| share > first), "half as wide, the line shows a larger share: {first:?}, then {shorter:?}");
    for (case, share) in [("shortening it is undone", undone), ("deleting it is undone", back), ("a line as wide is written elsewhere", written_elsewhere)] {
        assert!(share.is_some_and(|known| (known - first).abs() < 0.01), "{case}: {first:?}, then {share:?}");
    }
}

/// Covers EDITOR-136: while the view is scrolled to the right the bar stays, though nothing is wide any more, so that the user gets back.
#[test]
fn render_when_the_widest_line_goes_while_scrolled_to_the_right_should_keep_the_bar_until_scrolled_back() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, window) = shown_wide(&mut context, &format!("{}\nint count;\n", "x".repeat(900))).expect("the file can be written");
    let middle = cell(window, &editor, 0, 1.0);
    wheel(window, middle, point(-40.0, 0.0), Modifiers::none());
    window.run_until_parked();

    // Act
    change_model(window, &editor, |model| {
        model.set_selection(Selection::caret(ByteOffset::new(0)));
        model.delete_lines().expect("the line can be deleted");
    });
    let left = editor.read_with(window, |view, _| view.scroll_left);
    let while_scrolled = painted_thumb(window).is_some();
    wheel(window, middle, point(1_000.0, 0.0), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert!(left > 0.0, "the view is not scrolled to the right");
    assert_eq!((while_scrolled, painted_thumb(window)), (true, None), "scrolled to the right, then back");
}

/// Covers EDITOR-136: a wide line that a collapsed region hides does not count, and the line that the region starts on does.
#[test]
fn render_when_the_widest_line_is_hidden_in_a_collapsed_region_should_show_no_bar() {
    let wide = "x".repeat(900);
    for (text, is_shown_collapsed) in [(format!("class Shelf\n{{\n{wide}\n}}\n"), false), (format!("class Shelf{wide}\n{{\nint count;\n}}\n"), true)] {
        // Arrange
        let mut context = TestAppContext::single();
        let (editor, _folder, window) = shown_wide(&mut context, &text).expect("the file can be written");
        let mut seen = vec![painted_thumb(window).is_some()];

        // Act
        for _ in 0..2 {
            change_model(window, &editor, EditorModel::toggle_all_outlining);
            seen.push(painted_thumb(window).is_some());
        }

        // Assert
        assert_eq!(seen, [true, is_shown_collapsed, true], "expanded, collapsed, expanded");
    }
}

/// Opens a file of 220 KB, whose last line is the only wide one, in place of the editor in `window`, and stops as soon as its text is there, before anything
/// is worked out in the background.
///
/// # Errors
///
/// Returns why the file could not be written or is not there.
fn load_large_file(window: &mut VisualTestContext, folder: &TempDir) -> Result<Entity<EditorView>, String> {
    let path = folder.path().join("Large.txt");
    fs::write(&path, format!("{}{}", short_lines(20_000), "x".repeat(900))).map_err(|error| error.to_string())?;
    let large = window.update(|shown, app| {
        let opened = EditorView::open(path, app);
        if let Some(host) = shown.root::<EditorHost>().flatten() {
            host.update(app, |host_view, host_context| {
                host_view.editor = opened.clone();
                host_context.notify();
            });
        }
        opened
    });
    for _ in 0..10_000 {
        if large.read_with(window, |view, _| view.model().is_some()) {
            return Ok(large);
        }
        window.executor().tick();
    }
    Err("the file was not loaded".to_owned())
}

/// Covers EDITOR-136: when the width of a long file has been worked out, the bar appears, in both places, and the first visible line stays where it is.
#[test]
fn render_when_the_width_is_worked_out_later_should_show_the_bar_and_scroll_nothing() {
    for (location, expected) in [("in-bottom-bar", BarPlace::InBottomBar), ("above-bottom-bar", BarPlace::AboveBottomBar)] {
        // Arrange
        let mut context = TestAppContext::single();
        let (_editor, folder, window) = shown_wide(&mut context, "ab\n").expect("the file can be written");
        choose_bar_location(window, json!(location));
        let large = load_large_file(window, &folder).expect("the file can be opened");
        large.update(window, |view, view_context| {
            view.scroll_to(100.5, 0.0);
            view_context.notify();
        });
        let look = |shown: &mut VisualTestContext| (large.read_with(shown, |view, _| (view.scroll_top, view.scroll_left)), cell(shown, &large, 101, 0.0));
        let (before, bar_before) = (look(window), painted_thumb(window));

        // Act
        window.run_until_parked();

        // Assert
        assert_eq!(bar_before, None, "{location}: nothing wide is known yet");
        assert_eq!(bar_place(window), expected, "{location}: the last line is known now");
        assert_eq!(look(window), before, "{location}: nothing scrolls");
    }
}

/// Covers EDITOR-136: an edit made while the width is still being worked out counts, whatever the width was before it.
#[test]
fn render_when_the_text_changes_while_its_width_is_worked_out_should_go_by_the_new_text() {
    let end = short_lines(20_000).len();
    let cases = [
        ("the wide line is deleted", end..end + 900, "", false),
        ("another line is changed", 0..0, "y", true),
        ("the wide line is shortened to what fits", end + 5..end + 900, "", false),
    ];
    for (case, range, text, is_shown) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let (_editor, folder, window) = shown_wide(&mut context, "ab\n").expect("the file can be written");
        let large = load_large_file(window, &folder).expect("the file can be opened");

        // Act
        large.update_in(window, |view, editor_window, view_context| view.replace_text_in_range(Some(range), text, editor_window, view_context));
        window.run_until_parked();
        scroll_to_the_start(window, &large);

        // Assert
        assert_eq!(painted_thumb(window).is_some(), is_shown, "{case}");
    }
}

/// Covers EDITOR-136 and EDITOR-039: when the last visible line gets too wide while the user types in it, the row of the bar takes its room from the text area,
/// and the view scrolls so that the line can still be seen whole.
#[test]
fn render_when_typing_in_the_last_visible_line_makes_the_bar_appear_should_keep_that_line_in_view() {
    for (height, piece_length) in [400.0, 405.0, 410.0, 415.0].into_iter().flat_map(|height| [(height, 1), (height, 400)]) {
        // Arrange
        let mut context = TestAppContext::single();
        let (editor, _folder, window) = shown_wide(&mut context, &short_lines(200)).expect("the file can be written");
        choose_bar_location(window, json!("above-bottom-bar"));
        window.simulate_resize(size(px(600.0), px(height)));
        window.run_until_parked();
        let whole_rows = |view: &EditorView| Some(view.geometry?.rows_in(f32::from(view.text_bounds.get()?.size.height)));
        let row = editor.read_with(window, |view, _| whole_rows(view)).expect("the text is drawn") - 1;
        let line_end = ByteOffset::new(short_lines(row + 1).len() - 1);
        let bar_before = painted_thumb(window);
        change_model(window, &editor, |model| model.set_selection(Selection::caret(line_end)));

        // Act
        let piece = "x".repeat(piece_length);
        for _ in 0..400 / piece_length {
            editor.update_in(window, |view, editor_window, view_context| view.replace_text_in_range(None, &piece, editor_window, view_context));
            window.run_until_parked();
            if painted_thumb(window).is_some() {
                break;
            }
        }

        // Assert
        let case = format!("{piece_length} characters at a time in a window {height} px high");
        assert_eq!((bar_before, bar_place(window)), (None, BarPlace::AboveBottomBar), "{case}: before and after typing");
        let half_line = px(editor.read_with(window, |view, _| view.geometry.map_or(0.0, |geometry| geometry.line_height)) / 2.0);
        let area = editor.read_with(window, |view, _| view.text_bounds.get().unwrap_or_default());
        let middle = cell(window, &editor, row, 0.0).y;
        assert!(half_line > px(0.0) && middle - half_line >= area.top() - px(0.5), "{case}: the line starts in the text area");
        assert!(middle + half_line <= area.bottom() + px(0.5), "{case}: the line ends at {:?}, the text area at {:?}", middle + half_line, area.bottom());
    }
}

/// Covers EDITOR-136: however long the caret position beside it is, the horizontal scroll bar ends at the same place, and its thumb is as long. The bar's end
/// moves once the document gets so long that its last line needs more room.
#[test]
fn render_when_the_caret_moves_through_the_text_should_leave_the_horizontal_scroll_bar_and_its_thumb_as_they_are() {
    // Arrange
    let mut context = TestAppContext::single();
    let before_wide = short_lines(1_000);
    let text = format!("{before_wide}{}\n{}", "x".repeat(400), short_lines(1_000));
    let (editor, _folder, window) = shown_wide(&mut context, &text).expect("the file can be written");
    let look = |shown: &mut VisualTestContext| {
        let bar = shown.debug_bounds("editor-horizontal-scroll-bar").expect("the widest line does not fit");
        (bar, painted_thumb(shown).map(|thumb| thumb.size.width), shown.debug_bounds("editor-caret-position").map(|position| position.right()))
    };
    let opened = look(window);
    let mut seen = Vec::new();

    // Act
    for (case, offset) in [("the last line", text.len()), ("the end of the widest line", before_wide.len() + 400), ("the first line", 0)] {
        editor.update(window, |view, view_context| {
            view.model_mut().expect("the text is open").set_selection(Selection::caret(ByteOffset::new(offset)));
            view.reveal_caret();
            view_context.notify();
        });
        window.run_until_parked();
        seen.push((case, look(window)));
    }
    replace(window, &editor, 0..0, &short_lines(10_000));
    let longer = look(window);

    // Assert
    assert!(opened.2.is_some(), "the caret position is drawn");
    for (case, drawn) in seen {
        assert_eq!(drawn, opened, "the bar, the thumb's width and the right end of the caret position with the caret on {case}");
    }
    assert!(longer.0.right() < opened.0.right(), "with a digit more for the last line: {longer:?}, before {opened:?}");
}
