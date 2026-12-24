//! Integration tests for the line spacing of the text editor (specs/editor/line-spacing.md).

use gpui::{Modifiers, MouseButton, point, px};
use rustide_theme::Theme;
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{click, peek, peeking_shell_on},
    sticky_scroll::{code, put_caret_on, scroll_down, shell_with_code, sticky_numbers},
    text_surface_shell::{SurfaceShell, line_range, numbered_lines, place_of},
};

/// The setting.
const LINE_SPACING: &str = "editor.line-spacing";

/// The values of the setting, each with the factor that it stands for.
const VALUES: [(&str, f32); 6] = [("1.0", 1.0), ("1.15", 1.15), ("1.5", 1.5), ("2.0", 2.0), ("2.5", 2.5), ("3.0", 3.0)];

/// Returns what the state of the active document says at `pointer`, or null.
fn state_at(fixture: &EditorFixture, pointer: &str) -> Value {
    fixture.state().pointer(pointer).cloned().unwrap_or(Value::Null)
}

/// Chooses `value` for the setting and draws what came of it.
fn choose(shell: &mut SurfaceShell, value: &str) {
    shell.fixture.choose_setting(LINE_SPACING, json!(value));
    shell.draw();
}

/// Returns the top and the height of each selected row in `shell`, in logical pixels.
fn selected_rows(shell: &mut SurfaceShell) -> Vec<(f32, f32)> {
    let scale = shell.window.update(|window, _| window.scale_factor());
    let painted = shell.painted(|colors| colors.selection_fill);
    painted.iter().map(|quad| (quad.bounds.top().as_f32() / scale, quad.bounds.size.height.as_f32() / scale)).collect()
}

/// Covers LINESPACE-001: the setting is on its page with the documented values, and agents may change it.
#[test]
fn settings_when_read_should_have_the_line_spacing_with_its_values() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let listed = fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or_default();

    // Assert
    let all = listed.as_array().cloned().unwrap_or_default();
    let setting = all.iter().find(|each| each.get("name") == Some(&json!(LINE_SPACING))).cloned().unwrap_or_default();
    assert_eq!((&setting["value"], &setting["default"]), (&json!("1.0"), &json!("1.0")));
    assert_eq!(setting["allowed"], json!({ "kind": "choice", "values": VALUES.map(|(value, _)| value) }));
    assert_eq!((&setting["page"], &setting["label"]), (&json!("text-editor.general"), &json!("Line spacing")));
    assert_eq!(setting["isForUserOnly"], json!(false));
}

/// Covers LINESPACE-002, LINESPACE-003, LINESPACE-005 and LINESPACE-006: with each value the rows of an open document are drawn that much higher, one below the
/// other, fewer of them are in view, and the state says the value.
#[test]
fn line_spacing_when_each_value_is_chosen_should_draw_the_rows_that_much_higher() {
    let text = numbered_lines(200);
    let row = Theme::dark().metrics.editor_line_height.get();
    let mut rows_before = u64::MAX;
    for (value, factor) in VALUES {
        // Arrange
        let mut shell = SurfaceShell::new("notes.txt", &text).expect("the window can be opened");
        let end = line_range(&text, 3).end.to_string();
        shell.run("editor.set-selection", &[("anchor", "0"), ("head", &end)]);

        // Act
        choose(&mut shell, value);

        // Assert
        let rows = selected_rows(&mut shell);
        assert_eq!(rows.len(), 3, "{value}: {rows:?}");
        for (_, height) in &rows {
            assert!((height - (row * factor).round()).abs() <= 1.0, "{value}: a row is {height} high");
        }
        for pair in rows.windows(2) {
            assert!((pair[1].0 - pair[0].0 - pair[0].1).abs() <= 0.5, "{value}: no gap and nothing over another: {rows:?}");
        }
        let in_view = state_at(&shell.fixture, "/visibleRowCount").as_u64().unwrap_or_default();
        assert!(in_view < rows_before, "{value}: {in_view} rows in view, and {rows_before} with less spacing");
        rows_before = in_view;
        let told = state_at(&shell.fixture, "/lineSpacing").as_f64().unwrap_or_default();
        assert!((told - f64::from(factor)).abs() < 0.001, "{value}: {told}");
    }
}

/// Covers LINESPACE-002: at 1.0, chosen after another value, everything is painted where it was before.
#[test]
fn line_spacing_when_it_is_one_again_should_paint_everything_where_it_was() {
    // Arrange
    let text = numbered_lines(200);
    let mut shell = SurfaceShell::new("notes.txt", &text).expect("the window can be opened");
    let end = line_range(&text, 9).end.to_string();
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", &end)]);
    let painted = |surface: &mut SurfaceShell| {
        surface.draw();
        surface.window.update(|window, _| window.painted_quads()).iter().map(|quad| quad.bounds).collect::<Vec<_>>()
    };
    let before = painted(&mut shell);

    // Act
    choose(&mut shell, "2.0");
    let spaced = painted(&mut shell);
    choose(&mut shell, "1.0");

    // Assert
    assert_ne!(spaced, before);
    assert_eq!(painted(&mut shell), before);
}

/// Covers LINESPACE-002 with EDITOR-043: the spacing grows with the zoom.
#[test]
fn line_spacing_when_the_text_is_zoomed_should_grow_with_it() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "alpha\nbeta\n").expect("the window can be opened");
    shell.run("edit.select-all", &[]);
    choose(&mut shell, "1.5");
    let normal = selected_rows(&mut shell);

    // Act
    shell.run("editor.set-zoom", &[("percent", "200")]);

    // Assert
    let zoomed = selected_rows(&mut shell);
    let (first, second) = (normal.first().expect("a row is selected").1, zoomed.first().expect("a row is selected").1);
    assert!((second - 2.0 * first).abs() <= 1.0, "{second} at 200% and {first} at 100%");
}

/// Covers LINESPACE-003: a press of the pointer hits the row that is drawn there.
#[test]
fn pointer_down_when_the_rows_are_spaced_should_put_the_caret_in_the_row_that_is_drawn_there() {
    // Arrange
    let text = numbered_lines(200);
    let mut shell = SurfaceShell::new("notes.txt", &text).expect("the window can be opened");
    choose(&mut shell, "2.5");
    let place = place_of(&mut shell, line_range(&text, 8));

    // Act
    shell.window.simulate_mouse_down(place, MouseButton::Left, Modifiers::none());
    shell.window.simulate_mouse_up(place, MouseButton::Left, Modifiers::none());
    shell.draw();

    // Assert
    assert_eq!(state_at(&shell.fixture, "/caret/line"), json!(8));
}

/// Covers LINESPACE-003: a page has as many rows as are in view.
#[test]
fn page_down_when_the_rows_are_spaced_should_move_by_fewer_rows() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    let page = |surface: &mut SurfaceShell| {
        surface.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
        surface.run("editor.caret-page-down", &[]);
        state_at(&surface.fixture, "/caret/line").as_u64().unwrap_or_default()
    };
    let normal = page(&mut shell);

    // Act
    choose(&mut shell, "2.0");
    let spaced = page(&mut shell);

    // Assert
    assert!(spaced > 1 && spaced < normal, "line {spaced} after a page, and {normal} without spacing");
}

/// Covers LINESPACE-005: the row at the top of each pane stays there, and the text, the caret and the zoom stay as they are.
#[test]
fn line_spacing_when_it_changes_should_keep_the_top_row_of_both_panes() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run("window.split-editor", &[]);
    for _ in 0..40 {
        shell.run("editor.scroll-line-down", &[]);
    }
    shell.run("window.next-split-pane", &[]);
    for _ in 0..70 {
        shell.run("editor.scroll-line-down", &[]);
    }
    let seen = |surface: &SurfaceShell| ["/split", "/caret", "/zoomPercent", "/text", "/isModified"].map(|pointer| state_at(&surface.fixture, pointer));
    let before = seen(&shell);

    // Act
    choose(&mut shell, "3.0");

    // Assert
    assert_eq!(seen(&shell), before);
    assert_eq!(state_at(&shell.fixture, "/split/panes/0/firstVisibleLine"), json!(71));
    assert_eq!(state_at(&shell.fixture, "/split/panes/1/firstVisibleLine"), json!(41));
}

/// Covers LINESPACE-004 and LINESPACE-005: the open peek view keeps its height, which fewer rows of the document hold, and the editor in it follows.
#[test]
fn line_spacing_when_a_peek_view_is_open_should_keep_its_height_and_reach_the_editor_inside() {
    // Arrange
    let text = format!("class Use {{ Target target; }}\n{}", numbered_lines(100));
    let (mut shell, _service, _target) = peeking_shell_on(&text).expect("the window can be set up");
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);
    shell.draw();
    let seen = |surface: &mut SurfaceShell| {
        let height = surface.window.debug_bounds("editor-embedded").map_or(0.0, |bounds| f32::from(bounds.size.height));
        (peek(&surface.fixture)["rows"].as_u64().unwrap_or_default(), height)
    };
    let (rows, height) = seen(&mut shell);

    // Act
    choose(&mut shell, "2.0");

    // Assert
    let (spaced_rows, spaced_height) = seen(&mut shell);
    let row = Theme::dark().metrics.editor_line_height.get();
    assert!(spaced_rows < rows && spaced_rows * 2 >= rows, "{spaced_rows} rows, and {rows} before");
    assert!((spaced_height - height).abs() <= 2.0 * row, "{spaced_height} high, and {height} before");
    assert_eq!(peek(&shell.fixture)["editor"]["lineSpacing"], json!(2.0));
}

/// Covers LINESPACE-003 with STICKY-010 and STICKY-015: the lines that stay at the top are as high as the rows, and a click hits the one that is drawn there.
#[test]
fn sticky_lines_when_the_rows_are_spaced_should_be_as_high_as_rows_and_take_the_click() {
    let row = Theme::dark().metrics.editor_line_height.get();
    for (value, factor) in VALUES {
        // Arrange
        let mut shell = shell_with_code(true).expect("the window can be set up");
        choose(&mut shell, value);
        scroll_down(&shell.fixture, 60);
        put_caret_on(&shell.fixture, 75);
        shell.draw();
        let numbers = sticky_numbers(&shell.fixture.state());
        let lines = shell.window.debug_bounds("editor-sticky-lines").expect("lines stay at the top");

        // Act
        click(&mut shell, point(lines.left() + px(1_000.0), lines.center().y), Modifiers::none());

        // Assert
        assert_eq!(numbers, Some(vec![1, 3, 5]), "{value}");
        let expected = 3.0 * (row * factor).round();
        assert!((f32::from(lines.size.height) - expected).abs() < 0.1, "{value}: {lines:?} instead of {expected}");
        assert_eq!(state_at(&shell.fixture, "/caret"), json!({ "line": 3, "character": 17 }), "{value}: the end of the second one");
    }
}

/// Covers LINESPACE-005 with STICKY-020 and STICKY-021: the line of the caret is below the lines at the top, when the spacing changes and when the caret goes
/// up.
#[test]
fn caret_when_the_rows_are_spaced_should_stay_below_the_sticky_lines() {
    for (value, _) in VALUES {
        // Arrange
        let mut shell = shell_with_code(true).expect("the window can be set up");
        scroll_down(&shell.fixture, 60);
        put_caret_on(&shell.fixture, 64);
        shell.draw();
        let room_above = |surface: &mut SurfaceShell, line: usize| {
            let lines = surface.window.debug_bounds("editor-sticky-lines").expect("lines stay at the top");
            let row = lines.size.height / 3.0;
            f32::from(place_of(surface, line_range(&code(), line)).y - row / 2.0 - lines.bottom())
        };

        // Act
        choose(&mut shell, value);
        let after_change = room_above(&mut shell, 64);
        shell.run("editor.caret-up", &[]);
        let after_step = room_above(&mut shell, 63);

        // Assert
        assert_eq!(state_at(&shell.fixture, "/caret/line"), json!(63), "{value}");
        assert!(after_change > -1.0 && after_step > -1.0, "{value}: {after_change} and {after_step} between the lines and the caret");
    }
}

/// Covers LINESPACE-001 and LINESPACE-005: a document that is opened later has the spacing from the start, and a value that there is not counts as the default.
#[test]
fn open_file_when_a_line_spacing_was_chosen_should_open_with_it() {
    for (value, expected) in [(json!("1.5"), 1.5), (json!("7.0"), 1.0), (json!(2), 1.0)] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.choose_setting(LINE_SPACING, value.clone());

        // Act
        fixture.open("notes.txt", "alpha\n").expect("the file opens");

        // Assert
        assert_eq!(state_at(&fixture, "/lineSpacing"), json!(expected), "{value}");
    }
}
