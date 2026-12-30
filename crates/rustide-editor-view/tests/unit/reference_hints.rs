//! Unit tests for the reference hints of an [`EditorView`] drawn in a headless window (specs/editor/reference-hints.md).

use std::{fs, sync::Arc};

use gpui::{
    Context, Entity, IntoElement, Modifiers, MouseButton, ParentElement as _, Pixels, Point, Render, Styled as _, TestAppContext, VisualTestContext, Window,
    div, point, px,
};
use rustide_commands::CommandArguments;
use rustide_editor::{DisplayRow, EditorModel, Selection, fixtures::FakeStructureProvider};
use rustide_text::ByteOffset;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, SettingsRegistry, StatusMessage};
use tempfile::TempDir;

use crate::{
    EditorView, LanguageSupport,
    editor_commands::{CaretAction, CaretTarget, EditorAction, ViewAction},
    editor_frame::{EditorFrame, Viewport},
    reference_hints::SHOW_REFERENCE_HINTS,
    register_language,
};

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

/// Returns a class with `count` methods, each in a line of its own that begins a declaration, from line 3 on.
fn class_with_methods(count: usize) -> String {
    let methods = (0..count).map(|number| format!("    void Method{number}();")).collect::<Vec<_>>().join("\n");
    format!("using System;\nclass Shelf\n{{\n{methods}\n}}\n")
}

/// Opens `text` in an editor in a window, draws it, and waits until its declarations are known.
///
/// # Errors
///
/// Returns why the file could not be written.
fn show<'context>(context: &'context mut TestAppContext, text: &str) -> Result<(Entity<EditorView>, TempDir, &'context mut VisualTestContext), String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let path = folder.path().join("Shelf.cs");
    fs::write(&path, text).map_err(|error| error.to_string())?;
    let editor = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        register_language(
            app,
            LanguageSupport {
                can_handle: |_| true,
                structure_provider: Some(Arc::new(FakeStructureProvider)),
                line_comment: None,
                classifier: None,
                language_service: None,
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
        EditorView::open(path, app)
    });
    context.run_until_parked();
    let shown = editor.clone();
    let (_, window) = context.add_window_view(|_, _| EditorHost { editor: shown });
    window.run_until_parked();
    Ok((editor, folder, window))
}

/// Returns the window position in the first columns of `row`, `down` heights of a row below its top.
fn place(window: &mut VisualTestContext, editor: &Entity<EditorView>, row: usize, down: f32) -> Point<Pixels> {
    editor.read_with(window, |view, _| {
        let (Some(bounds), Some(geometry)) = (view.text_bounds.get(), view.geometry) else { return point(px(0.0), px(0.0)) };
        let top = view.y_of_row(&geometry, DisplayRow::new(row));
        point(bounds.origin.x + px(geometry.text_left + 1.0), bounds.origin.y + px(top + down * geometry.line_height))
    })
}

/// Returns the line of the caret.
fn caret_line(window: &mut VisualTestContext, editor: &Entity<EditorView>) -> Option<usize> {
    editor.read_with(window, |view, _| Some(view.model()?.caret_line().get()))
}

/// Runs `action` in `editor`, as a command does, and draws.
fn run(window: &mut VisualTestContext, editor: &Entity<EditorView>, action: EditorAction) {
    let outcome = editor.update(window, |view, view_context| view.run_action(action, &CommandArguments::default(), view_context));
    assert_eq!(outcome, Ok(()));
    window.run_until_parked();
}

/// Scrolls `editor` to `top` heights of a row and draws.
fn scroll(window: &mut VisualTestContext, editor: &Entity<EditorView>, top: f32) {
    editor.update(window, |view, view_context| {
        view.scroll_to(top, 0.0);
        view_context.notify();
    });
    window.run_until_parked();
}

/// Shows or hides the hints by their setting.
fn set_shown(window: &mut VisualTestContext, is_shown: bool) {
    window.update(|_, app| SettingsRegistry::set(app, &SHOW_REFERENCE_HINTS, is_shown));
    window.run_until_parked();
}

/// Covers REFHINT-004 and REFHINT-006.
#[test]
fn pointer_down_when_pressed_on_a_hint_should_do_nothing_and_beside_it_place_the_caret() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, window) = show(&mut context, &class_with_methods(5)).expect("the file can be written");
    for (row, down, expected) in [(4, 0.5, 4), (3, -0.3, 4), (3, 0.5, 3), (4, -0.1, 3), (2, 0.9, 2), (1, 0.1, 1), (1, -0.1, 1), (0, 0.5, 0)] {
        let position = place(window, &editor, row, down);

        // Act
        window.simulate_mouse_down(position, MouseButton::Left, Modifiers::none());
        window.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());

        // Assert
        assert_eq!(caret_line(window, &editor), Some(expected), "{down} below row {row}");
    }
}

/// Covers REFHINT-001, REFHINT-003 and REFHINT-004: where the hint is, and what goes on through it.
#[test]
fn build_when_declarations_are_known_should_put_a_hint_between_the_rows() {
    // Arrange
    let mut context = TestAppContext::single();
    let text = "using System;\nclass Shelf\n{\n    void First();\n\n    void Last();\n}\n";
    let (editor, _folder, window) = show(&mut context, text).expect("the file can be written");
    let caret = text.find("void Last").unwrap_or_default();
    editor.update(window, |view, _| view.model_mut().map(|model| model.set_selection(Selection::caret(ByteOffset::new(caret))))).expect("the file is open");

    // Act
    let (frame, geometry) = editor
        .read_with(window, |view, _| {
            let (model, geometry) = (view.model()?, view.geometry?);
            Some((EditorFrame::build(model, &geometry, Viewport { scroll_top: 0.0, scroll_left: 0.0, width: 800.0, height: 600.0 }), geometry))
        })
        .expect("the editor was drawn");

    // Assert
    let tops: Vec<f32> = frame.rows.iter().map(|row| row.top).collect();
    let top = |row: usize| tops.get(row).copied().unwrap_or(f32::NAN);
    let is_near = |first: f32, second: f32| (first - second).abs() < 0.01;
    assert_eq!(frame.rows.iter().map(|row| row.number).collect::<Vec<_>>(), (1..=8).collect::<Vec<_>>(), "a hint has no number");
    assert!(is_near(geometry.hint_height, 13.0) && is_near(geometry.line_height, 17.0), "{geometry:?}");
    assert!(is_near(top(1), 17.0 + 13.0) && is_near(top(2) - top(1), 17.0) && is_near(top(3) - top(2), 30.0), "{tops:?}");
    let hints: Vec<(bool, &str)> = frame.hints.iter().zip([1, 3, 5]).map(|(hint, row)| (is_near(hint.top + 13.0, top(row)), hint.text.as_str())).collect();
    assert_eq!(hints, [(true, "- references"); 3]);
    let lefts: Vec<f32> = frame.hints.iter().map(|hint| (hint.left - geometry.text_left) / geometry.character_width).collect();
    assert!(lefts.iter().zip([0.0, 4.0, 4.0]).all(|(left, column)| is_near(*left, column)), "{lefts:?}");
    assert!(frame.caret_line_top.is_some_and(|caret_top| is_near(caret_top, top(5))), "the box of the caret's line leaves the hint out");
    let guide = frame.guides.first().expect("the class has a guide");
    assert!(is_near(guide.top, top(2) + 17.0) && is_near(guide.bottom, top(6)), "the guide goes on through the hints: {guide:?}");
    let outline = frame.outlines.first().expect("the class has a glyph");
    assert!(is_near(outline.header_top, top(1)) && is_near(outline.bottom, top(6) + 17.0), "{outline:?}");
}

/// Covers REFHINT-011 and REFHINT-040: neither the hints nor the zoom move the first line in view.
#[test]
fn set_setting_when_scrolled_should_keep_the_first_line_in_its_place() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, window) = show(&mut context, &class_with_methods(200)).expect("the file can be written");
    scroll(window, &editor, 100.25);
    let look = |shown: &mut VisualTestContext| editor.read_with(shown, |view, _| (view.row_at_top(), view.offset_of_row(view.row_at_top()) - view.scroll_top));
    let before = look(window);
    let mut seen = Vec::new();

    // Act
    for step in 0..4 {
        match step {
            0 | 1 => set_shown(window, step == 1),
            _ => run(window, &editor, EditorAction::View(if step == 2 { ViewAction::ZoomIn } else { ViewAction::ZoomOut })),
        }
        seen.push((look(window), editor.read_with(window, |view, _| view.scroll_top)));
    }

    // Assert
    assert!(before.0 > DisplayRow::new(50) && before.0 < DisplayRow::new(99), "{before:?}");
    for (index, (place, _)) in seen.iter().enumerate() {
        assert!(place.0 == before.0 && (place.1 - before.1).abs() < 0.05, "step {index}: {place:?} instead of {before:?}");
    }
    let tops: Vec<f32> = seen.iter().map(|(_, top)| *top).collect();
    assert!(tops.first() < tops.get(1), "the hints above take room: {tops:?}");
}

/// Covers REFHINT-011: an edit that takes hints away above the view moves nothing in it.
#[test]
fn follow_action_when_an_edit_takes_hints_away_above_should_keep_the_first_line() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, window) = show(&mut context, &class_with_methods(100)).expect("the file can be written");
    scroll(window, &editor, 80.0);
    let top = editor.read_with(window, |view, _| view.row_at_top());
    let y_before = place(window, &editor, top.get(), 0.0);

    // Act
    editor.update(window, |view, view_context| {
        let Ok(model) = view.model_mut() else { return };
        let caret = model.selection().head;
        let name = model.snapshot().to_text().find("void Method3").unwrap_or_default();
        model.set_selection(Selection::new(ByteOffset::new(name), ByteOffset::new(name + "void Method3".len())));
        assert_eq!(model.insert_text("// nothing"), Ok(()));
        model.set_selection(Selection::caret(caret));
        view.follow_rows();
        view_context.notify();
    });
    window.run_until_parked();

    // Assert
    let y_after = place(window, &editor, top.get(), 0.0);
    assert!(f32::from(y_after.y - y_before.y).abs() < 0.1, "{y_before:?} became {y_after:?}");
}

/// Covers REFHINT-004: the caret moves by rows of text, and a page leaves none out that was not in view.
#[test]
fn run_action_when_the_caret_moves_past_hints_should_go_from_row_to_row() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, window) = show(&mut context, &class_with_methods(200)).expect("the file can be written");
    let in_view = |shown: &mut VisualTestContext| editor.read_with(shown, |view, _| (view.row_at_top().get(), view.row_at_top().get() + view.rows_below_top()));

    // Act
    run(window, &editor, EditorAction::Caret(CaretAction::Move(CaretTarget::Down)));
    run(window, &editor, EditorAction::Caret(CaretAction::Move(CaretTarget::Down)));
    let after_two_steps = caret_line(window, &editor);
    let mut pages = Vec::new();
    for _ in 0..4 {
        let (_, last) = in_view(window);
        run(window, &editor, EditorAction::Caret(CaretAction::Move(CaretTarget::PageDown)));
        pages.push((last, caret_line(window, &editor).unwrap_or_default(), in_view(window)));
    }

    // Assert
    assert_eq!(after_two_steps, Some(2));
    for (last, line, (first_now, last_now)) in pages {
        assert!(line > 2 && first_now <= last + 1, "the view begins at {first_now} when {last} was the last row in view");
        assert!((first_now..=last_now).contains(&line), "{line} is not in {first_now}..={last_now}");
    }
}

/// Covers REFHINT-001: scrolling up to a declaration shows its hint too.
#[test]
fn reveal_caret_when_the_caret_goes_up_out_of_view_should_show_the_hint_above_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, window) = show(&mut context, &class_with_methods(100)).expect("the file can be written");
    scroll(window, &editor, 80.0);

    // Act
    run(window, &editor, EditorAction::Caret(CaretAction::Move(CaretTarget::Down)));

    // Assert
    let (top, offset, hint) = editor.read_with(window, |view, _| (view.scroll_top, view.offset_of_row(DisplayRow::new(1)), view.hint_height));
    assert_eq!(caret_line(window, &editor), Some(1));
    assert!((offset - hint - top).abs() < 0.01, "the view begins at {top}, the line at {offset}");
}

/// Covers REFHINT-003: the scroll bar reaches the last line, whatever is between the rows.
#[test]
fn scroll_to_when_past_the_end_should_stop_at_the_last_line() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, window) = show(&mut context, &class_with_methods(50)).expect("the file can be written");

    // Act
    scroll(window, &editor, 10_000.0);

    // Assert
    let (top, last, count, height) = editor.read_with(window, |view, _| {
        (view.row_at_top(), view.last_row(), view.model().map(EditorModel::snapshot).map_or(0, |text| text.line_count()), view.scrolled_height())
    });
    assert_eq!((top, last), (DisplayRow::new(count - 1), DisplayRow::new(count - 1)));
    assert!(height > count + 30, "the hints count for the scroll bar: {height} of {count} rows");
}

/// Covers REFHINT-011: at the very top of the text the view stays there, so that a hint above the first line is seen.
#[test]
fn set_setting_when_the_first_line_has_a_hint_should_show_it_at_the_top() {
    // Arrange
    let mut context = TestAppContext::single();
    let (editor, _folder, window) = show(&mut context, "class Shelf\n{\n}\n").expect("the file can be written");
    let look = |shown: &mut VisualTestContext| {
        editor.read_with(shown, |view, app| (view.scroll_top, view.offset_of_row(DisplayRow::new(0)), view.hints_state(app).len()))
    };
    let opened = look(window);

    // Act
    set_shown(window, false);
    let hidden = look(window);
    set_shown(window, true);

    // Assert
    assert_eq!(hidden, (0.0, 0.0, 0));
    assert_eq!(look(window), opened);
    assert!(opened.0 < opened.1 && opened.2 == 1, "the hint is above the view: {opened:?}");
}
