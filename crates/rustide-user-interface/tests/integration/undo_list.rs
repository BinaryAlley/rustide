//! Integration tests for the lists under Undo and Redo on the toolbar, with the mouse and the keyboard (UNDOREDO-020 to UNDOREDO-029).

use gpui::{Bounds, Modifiers, Pixels, Point, Quad, ScaledPixels, ScrollDelta, ScrollEvent, TouchPhase, VisualTestContext, point, px};
use rustide_commands::CommandOutcome;
use rustide_theme::Theme;
use rustide_user_interface::{UndoDirection, to_color};
use serde_json::{Value, json};

use crate::undo_shell::{Place, REDO, REDO_STEPS, UNDO, UndoShell, bounds_of, click, list_of, point_at, texts};

/// The commands, the state and the debug selectors of one of the two lists.
#[derive(Debug, Clone, Copy)]
struct ListNames {
    /// The way its steps go.
    direction: UndoDirection,
    /// The state that shows it.
    state: &'static str,
    /// The command that opens it.
    open: &'static str,
    /// The command that closes it.
    close: &'static str,
    /// The button it hangs from.
    button: &'static str,
    /// The button's drop-down part.
    drop_down: &'static str,
    /// The list itself.
    list: &'static str,
    /// Its count line.
    count_line: &'static str,
    /// The word its count line starts with.
    word: &'static str,
}

/// The Undo list.
const UNDO_LIST: ListNames = ListNames {
    direction: UndoDirection::Undo,
    state: "shell.undo-steps",
    open: "edit.undo-list",
    close: "edit.close-undo-list",
    button: "edit.undo-button",
    drop_down: "edit.undo-list-drop-down",
    list: "undo-list",
    count_line: "undo-list-count-line",
    word: "Undo",
};

/// The Redo list.
const REDO_LIST: ListNames = ListNames {
    direction: UndoDirection::Redo,
    state: "shell.redo-steps",
    open: "edit.redo-list",
    close: "edit.close-redo-list",
    button: "edit.redo-button",
    drop_down: "edit.redo-list-drop-down",
    list: "redo-list",
    count_line: "redo-list-count-line",
    word: "Redo",
};

impl ListNames {
    /// Returns the debug selector of the row at `index`, counted from 0 at the top.
    fn row(self, index: usize) -> &'static str {
        Box::leak(format!("{}-row-{index}", self.list).into_boxed_str())
    }

    /// Returns what the state shows of the list while it is open with `count` selected rows.
    fn open_with(self, count: usize) -> Value {
        let noun = if count == 1 { "Action" } else { "Actions" };
        json!({ "isListOpen": true, "selectedCount": count, "countLine": format!("{} {count} {noun}", self.word) })
    }

    /// Returns where the row at `index` is drawn, if it is and lies completely between the top of the list and its count line.
    fn whole_row(self, window: &mut VisualTestContext, index: usize) -> Option<Bounds<Pixels>> {
        let (list, count_line) = (bounds_of(window, self.list), bounds_of(window, self.count_line));
        window.debug_bounds(self.row(index)).filter(|row| row.top() >= list.top() && row.bottom() <= count_line.top())
    }
}

/// What the state shows of a list that is closed.
fn closed() -> Value {
    json!({ "isListOpen": false, "selectedCount": 0, "countLine": null })
}

/// Opens the window with a document that has `count` steps to undo and as many to redo, and gives the document the focus. Returns the document's path.
fn shell_with_steps(count: usize) -> Result<(UndoShell, VisualTestContext, String), String> {
    let mut shell = UndoShell::new()?;
    let window = shell.open_window();
    let document = shell.open("list.txt");
    let names: Vec<&'static str> = ["Typing", "New Line", "Paste", "Delete"].into_iter().cycle().take(2 * count).collect();
    shell.edit(&document, &names);
    shell.run("edit.undo-steps", &[("count", &count.to_string())]);
    Ok((shell, window, document))
}

/// Turns the mouse wheel at `position` by `rows` rows of 22 px, down when positive.
fn wheel(window: &mut VisualTestContext, position: Point<Pixels>, rows: f32) {
    let delta = ScrollDelta::Pixels(point(px(0.0), px(-22.0 * rows)));
    window.simulate_event(ScrollEvent { position, delta, modifiers: Modifiers::none(), touch_phase: TouchPhase::Moved, ..ScrollEvent::default() });
    window.run_until_parked();
}

/// Covers UNDOREDO-006, UNDOREDO-020, UNDOREDO-022 and MAINWIN-041: the list hangs from its button with the first row alone selected.
#[test]
fn simulate_click_when_a_drop_down_part_is_clicked_should_open_its_list_under_the_button() {
    for names in [UNDO_LIST, REDO_LIST] {
        // Arrange
        let (shell, mut window, document) = shell_with_steps(4).expect("the shell can be set up");
        let before = list_of(&shell.state(names.state));

        // Act
        click(&mut window, names.drop_down);

        // Assert
        let (button, list, count_line) = (bounds_of(&mut window, names.button), bounds_of(&mut window, names.list), bounds_of(&mut window, names.count_line));
        assert_eq!((before, list_of(&shell.state(names.state))), (closed(), names.open_with(1)), "case: {names:?}");
        assert!((list.left() - button.left()).abs() <= px(1.0) && (list.top() - button.bottom()).abs() <= px(1.0), "case: {names:?}: {list:?} {button:?}");
        let rows: Vec<Bounds<Pixels>> = (0..4).filter_map(|index| names.whole_row(&mut window, index)).collect();
        assert_eq!(rows.len(), 4, "case: {names:?}: every row shows");
        assert!(rows.windows(2).all(|pair| pair[0].bottom() == pair[1].top() && pair[0].size == pair[1].size), "case: {names:?}: {rows:?}");
        assert!(count_line.bottom() <= list.bottom() && count_line.size.height > rows[0].size.height, "case: {names:?}: {count_line:?} {list:?}");
        assert_eq!(window.debug_bounds(names.row(4)), None, "case: {names:?}: there is no fifth row");
        assert_eq!(shell.taken(&document).len(), 1, "case: {names:?}: opening it takes no step");
    }
}

/// Covers UNDOREDO-022 and UNDOREDO-024: the selection always reaches from the first row to the one under the pointer, and the count line follows it.
#[test]
fn simulate_mouse_move_when_the_pointer_moves_over_rows_should_select_from_the_first_down_to_it() {
    for names in [UNDO_LIST, REDO_LIST] {
        // Arrange
        let (shell, mut window, _document) = shell_with_steps(5).expect("the shell can be set up");
        click(&mut window, names.drop_down);

        for (index, case) in [(2, "down to the third row"), (4, "down to the last row"), (1, "up again"), (0, "back to the first row")] {
            // Act
            point_at(&mut window, names.row(index));

            // Assert
            assert_eq!(list_of(&shell.state(names.state)), names.open_with(index + 1), "case: {case}: {names:?}");
        }

        point_at(&mut window, names.row(3));
        let list = bounds_of(&mut window, names.list);
        for (position, case) in
            [(bounds_of(&mut window, names.count_line).center(), "over the count line"), (list.bottom_right() + point(px(60.0), px(60.0)), "outside the list")]
        {
            // Act
            window.simulate_mouse_move(position, None, Modifiers::none());
            window.run_until_parked();

            // Assert
            assert_eq!(list_of(&shell.state(names.state)), names.open_with(4), "case: {case}: {names:?}");
        }
    }
}

/// Covers UNDOREDO-006 and UNDOREDO-023: a click takes all the selected steps at once, closes the list and leaves the focus where it was.
#[test]
fn simulate_click_when_a_row_is_clicked_should_take_every_step_down_to_it_at_once() {
    for names in [UNDO_LIST, REDO_LIST] {
        for (index, place) in [(0, Place::Document), (3, Place::ToolWindow)] {
            // Arrange
            let (shell, mut window, document) = shell_with_steps(5).expect("the shell can be set up");
            shell.focus(&mut window, place);
            click(&mut window, names.drop_down);

            // Act
            click(&mut window, names.row(index));

            // Assert
            assert_eq!(shell.taken(&document).get(1..), Some([(names.direction, index + 1)].as_slice()), "case: row {index} of {names:?}");
            assert_eq!(list_of(&shell.state(names.state)), closed(), "case: row {index} of {names:?}");
            assert_eq!(window.debug_bounds(names.list), None, "case: row {index} of {names:?}");
            assert_eq!(shell.focused(&mut window), place, "case: row {index} of {names:?}");
        }
    }
}

/// Covers UNDOREDO-024: the count line is not a row.
#[test]
fn simulate_click_when_the_count_line_is_clicked_should_do_nothing_and_leave_the_list_open() {
    for names in [UNDO_LIST, REDO_LIST] {
        // Arrange
        let (shell, mut window, document) = shell_with_steps(5).expect("the shell can be set up");
        click(&mut window, names.drop_down);
        point_at(&mut window, names.row(2));

        // Act
        click(&mut window, names.count_line);

        // Assert
        assert_eq!(shell.taken(&document).len(), 1, "case: {names:?}");
        assert_eq!(list_of(&shell.state(names.state)), names.open_with(3), "case: {names:?}");
        assert!(window.debug_bounds(names.list).is_some(), "case: {names:?}");
    }
}

/// Covers UNDOREDO-027: the keys change how many rows are selected, between one and all, and scroll the last selected row into view.
#[test]
fn simulate_keystrokes_when_the_list_is_open_should_change_the_selection_and_show_its_last_row() {
    for names in [UNDO_LIST, REDO_LIST] {
        // Arrange
        let (shell, mut window, document) = shell_with_steps(35).expect("the shell can be set up");
        shell.run(names.open, &[]);
        let page = (0..35).filter(|index| names.whole_row(&mut window, *index).is_some()).count();
        let cases = [
            ("up", 1),
            ("down", 2),
            ("down down", 4),
            ("up", 3),
            ("pagedown", 3 + page),
            ("pageup", 3),
            ("pageup", 1),
            ("end", 35),
            ("down", 35),
            ("pagedown", 35),
            ("up", 34),
            ("home", 1),
        ];

        for (position, (keys, expected)) in cases.into_iter().enumerate() {
            // Act
            window.simulate_keystrokes(keys);
            window.run_until_parked();

            // Assert
            let case = format!("{position}: {keys}: {names:?}");
            assert_eq!(list_of(&shell.state(names.state)), names.open_with(expected), "case: {case}");
            assert!(names.whole_row(&mut window, expected - 1).is_some(), "case: {case}: the last selected row is in view");
        }
        assert_eq!(shell.taken(&document).len(), 1, "case: {names:?}: selecting takes no step");
    }
}

/// Covers UNDOREDO-006 and UNDOREDO-027: Enter takes the selected steps as a click does.
#[test]
fn simulate_keystrokes_when_enter_is_pressed_should_take_the_selected_steps_and_close_the_list() {
    for names in [UNDO_LIST, REDO_LIST] {
        // Arrange
        let (shell, mut window, document) = shell_with_steps(5).expect("the shell can be set up");
        shell.focus(&mut window, Place::Document);
        click(&mut window, names.drop_down);

        // Act
        window.simulate_keystrokes("down down enter");
        window.run_until_parked();

        // Assert
        assert_eq!(shell.taken(&document).get(1..), Some([(names.direction, 3)].as_slice()), "case: {names:?}");
        assert_eq!((list_of(&shell.state(names.state)), shell.focused(&mut window)), (closed(), Place::Document), "case: {names:?}");
    }
}

/// Covers UNDOREDO-006, UNDOREDO-028 and UNDOREDO-060: every way to close the list takes no step and gives the focus back.
#[test]
fn simulate_input_when_the_list_is_dismissed_should_close_it_without_taking_a_step() {
    for names in [UNDO_LIST, REDO_LIST] {
        for case in ["esc", "a click outside", "a click on the drop-down part", "the close command", "the window loses the focus"] {
            // Arrange
            let (shell, mut window, document) = shell_with_steps(5).expect("the shell can be set up");
            shell.focus(&mut window, Place::ToolWindow);
            click(&mut window, names.drop_down);
            point_at(&mut window, names.row(2));
            let was_open = list_of(&shell.state(names.state));

            // Act
            match case {
                "esc" => window.simulate_keystrokes("escape"),
                "a click outside" => click(&mut window, "stepped-document"),
                "a click on the drop-down part" => click(&mut window, names.drop_down),
                "the close command" => assert_eq!(shell.run(names.close, &[]), CommandOutcome::Completed, "case: {case}"),
                _ => window.deactivate_window(),
            }
            window.run_until_parked();

            // Assert
            assert_eq!(was_open, names.open_with(3), "case: {case}: {names:?}");
            assert_eq!(list_of(&shell.state(names.state)), closed(), "case: {case}: {names:?}");
            assert_eq!(window.debug_bounds(names.list), None, "case: {case}: {names:?}");
            assert_eq!(shell.taken(&document).len(), 1, "case: {case}: {names:?}");
            assert_eq!(shell.focused(&mut window), Place::ToolWindow, "case: {case}: {names:?}");
        }
    }
}

/// Covers UNDOREDO-028: when the history changes in another way, the list closes, so a click never takes other steps than the ones the user saw.
#[test]
fn run_when_the_history_changes_while_the_list_is_open_should_close_the_list() {
    for names in [UNDO_LIST, REDO_LIST] {
        for case in ["an edit", "an undo", "a redo", "another document is activated", "the document is closed"] {
            // Arrange
            let (shell, mut window, document) = shell_with_steps(5).expect("the shell can be set up");
            shell.run(names.open, &[]);
            let was_open = window.debug_bounds(names.list).is_some();

            // Act
            match case {
                "an edit" => shell.edit(&document, &["Paste"]),
                "an undo" => drop(shell.run(UNDO, &[])),
                "a redo" => drop(shell.run(REDO, &[])),
                "another document is activated" => drop(shell.open("other-list.txt")),
                _ => drop(shell.run("window.close-document", &[])),
            }

            // Assert
            assert!(was_open, "case: {case}: {names:?}");
            assert_eq!(list_of(&shell.state(names.state)), closed(), "case: {case}: {names:?}");
            assert_eq!(window.debug_bounds(names.list), None, "case: {case}: {names:?}");
        }
    }
}

/// Covers UNDOREDO-028: an edit of a document whose steps the list does not show leaves it open.
#[test]
fn run_when_another_history_changes_while_the_list_is_open_should_leave_the_list_open() {
    // Arrange
    let (shell, mut window, document) = shell_with_steps(5).expect("the shell can be set up");
    let other = shell.open("background.txt");
    shell.run("window.activate-document", &[("path", &document)]);
    shell.run(UNDO_LIST.open, &[]);

    // Act
    shell.edit(&other, &["Paste"]);

    // Assert
    assert_eq!(list_of(&shell.state(UNDO_LIST.state)), UNDO_LIST.open_with(1));
    assert!(window.debug_bounds(UNDO_LIST.list).is_some());
}

/// Covers UNDOREDO-060 and UNDOREDO-063: the lists open and close by command without a window, and the state tells.
#[test]
fn run_when_a_list_is_opened_without_a_window_should_show_it_in_the_state_until_it_is_closed() {
    // Arrange
    let shell = UndoShell::new().expect("the shell can be set up");
    let document = shell.open("headless.txt");
    shell.edit(&document, &["Typing", "Paste"]);
    shell.run(UNDO, &[]);

    for names in [UNDO_LIST, REDO_LIST] {
        // Act
        let opened = shell.run(names.open, &[]);
        let while_open = list_of(&shell.state(names.state));
        let closing = shell.run(names.close, &[]);

        // Assert
        assert_eq!((opened, closing), (CommandOutcome::Completed, CommandOutcome::Completed), "case: {names:?}");
        assert_eq!(while_open, names.open_with(1), "case: {names:?}");
        assert_eq!(list_of(&shell.state(names.state)), closed(), "case: {names:?}");
    }
}

/// Covers UNDOREDO-025: the width is fixed, the height follows the number of steps up to ten rows, and the scroll bar comes with more.
#[test]
fn render_when_the_number_of_steps_differs_should_grow_to_ten_rows_and_keep_its_width() {
    // Arrange
    let long_name = "A step whose name is far longer than the list is wide, so that it cannot be shown whole on its row";
    let mut sizes = Vec::new();

    for (count, name) in [(1, "Typing"), (9, long_name), (10, "Typing"), (11, long_name), (500, "Typing")] {
        let mut shell = UndoShell::new().expect("the shell can be set up");
        let mut window = shell.open_window();
        let document = shell.open("size.txt");
        shell.edit(&document, &vec![name; count]);

        // Act
        shell.run(UNDO_LIST.open, &[]);

        // Assert
        let shown = (0..count.min(30)).filter(|index| UNDO_LIST.whole_row(&mut window, *index).is_some()).count();
        assert_eq!(shown, count.min(10), "case: {count} steps");
        assert_eq!(window.debug_bounds("undo-list-scroll-bar").is_some(), count > 10, "case: {count} steps");
        let (list, row) = (bounds_of(&mut window, UNDO_LIST.list), bounds_of(&mut window, UNDO_LIST.row(0)));
        assert!(row.left() >= list.left() && row.right() <= list.right(), "case: {count} steps: {row:?} {list:?}");
        sizes.push(list.size);
    }
    assert!(sizes.iter().all(|size| size.width == sizes[0].width), "{sizes:?}");
    assert!(sizes[0].height < sizes[1].height && sizes[1].height < sizes[2].height, "{sizes:?}");
    assert!(sizes[3].height == sizes[2].height && sizes[4].height == sizes[2].height, "{sizes:?}");
}

/// Covers UNDOREDO-026: in a very long history only the names of rows in view are read, and the last step can be reached.
#[test]
fn render_when_there_are_100_000_steps_should_read_only_the_names_in_view_and_reach_the_last_one() {
    // Arrange
    let mut shell = UndoShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let document = shell.open("long.txt");
    shell.edit(&document, &vec!["Typing"; 100_000]);

    // Act
    click(&mut window, UNDO_LIST.drop_down);
    window.simulate_keystrokes("end");
    window.run_until_parked();
    let asked = shell.asked(&document);
    let is_last_in_view = UNDO_LIST.whole_row(&mut window, 99_999).is_some();
    window.simulate_keystrokes("enter");
    window.run_until_parked();

    // Assert
    assert!(!asked.is_empty() && asked.iter().all(|range| range.len() <= 50), "only a few names are read at a time: {asked:?}");
    assert!(is_last_in_view);
    assert_eq!(shell.taken(&document), [(UndoDirection::Undo, 100_000)]);
}

/// Covers UNDOREDO-024 and UNDOREDO-026: the wheel scrolls the rows under the count line, and the row that comes to lie under the pointer is the last selected.
#[test]
fn simulate_event_when_the_wheel_turns_over_the_list_should_scroll_and_select_down_to_the_row_under_the_pointer() {
    // Arrange
    let (shell, mut window, _document) = shell_with_steps(60).expect("the shell can be set up");
    click(&mut window, UNDO_LIST.drop_down);
    point_at(&mut window, UNDO_LIST.row(4));
    let (pointer, count_line) = (bounds_of(&mut window, UNDO_LIST.row(4)).center(), bounds_of(&mut window, UNDO_LIST.count_line));

    for (rows, expected) in [(7.0, 12), (-2.0, 10), (1000.0, 55), (-1000.0, 5)] {
        // Act
        wheel(&mut window, pointer, rows);

        // Assert
        assert_eq!(list_of(&shell.state(UNDO_LIST.state)), UNDO_LIST.open_with(expected), "case: {rows} rows");
        assert!(bounds_of(&mut window, UNDO_LIST.row(expected - 1)).contains(&pointer), "case: {rows} rows");
        assert_eq!(bounds_of(&mut window, UNDO_LIST.count_line), count_line, "case: {rows} rows: the count line stays in view");
    }
}

/// Covers UNDOREDO-029 and THEMEDARK-142: the selected rows are one filled block with one border around it.
#[test]
fn render_when_several_rows_are_selected_should_fill_them_as_one_block() {
    // Arrange
    let colors = Theme::dark().colors;
    let (fill, border) = (to_color(colors.highlight_fill), to_color(colors.highlight_border));
    let (_shell, mut window, _document) = shell_with_steps(5).expect("the shell can be set up");
    click(&mut window, UNDO_LIST.drop_down);

    for count in [1, 3, 5] {
        // Act
        point_at(&mut window, UNDO_LIST.row(count - 1));

        // Assert
        let (top_row, bottom_row, list) =
            (bounds_of(&mut window, UNDO_LIST.row(0)), bounds_of(&mut window, UNDO_LIST.row(count - 1)), bounds_of(&mut window, UNDO_LIST.list));
        let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
        let is_in_list = |quad: &&Quad| list.scale(scale_factor).contains(&quad.bounds.center());
        let filled: Vec<Bounds<ScaledPixels>> =
            quads.iter().filter(is_in_list).filter(|quad| quad.background.as_solid() == Some(fill)).map(|quad| quad.bounds).collect();
        let bordered: Vec<Bounds<ScaledPixels>> = quads.iter().filter(is_in_list).filter(|quad| quad.border_color == border).map(|quad| quad.bounds).collect();
        assert_eq!(filled.len(), 1, "case: {count} rows: {filled:?}");
        assert!(!bordered.is_empty() && bordered.iter().all(|bounds| *bounds == filled[0]), "case: {count} rows: {bordered:?}");
        let (top, bottom) = (top_row.scale(scale_factor).top(), bottom_row.scale(scale_factor).bottom());
        assert_eq!((filled[0].top(), filled[0].bottom()), (top, bottom), "case: {count} rows");
    }
}

/// Covers UNDOREDO-035 at the lists: choosing the same number of rows in the other list goes back.
#[test]
fn simulate_click_when_the_same_row_is_chosen_in_the_other_list_should_bring_the_steps_back() {
    // Arrange
    let (shell, mut window, document) = shell_with_steps(5).expect("the shell can be set up");
    shell.run(REDO_STEPS, &[("count", "5")]);
    let before = shell.steps(&document);

    // Act
    click(&mut window, UNDO_LIST.drop_down);
    click(&mut window, UNDO_LIST.row(3));
    let undone = shell.steps(&document);
    click(&mut window, REDO_LIST.drop_down);
    click(&mut window, REDO_LIST.row(3));

    // Assert
    assert_eq!((undone.0.len(), undone.1.len()), (6, 4));
    assert_eq!(undone.1.first(), before.0.get(3), "the step undone last is redone first");
    assert_eq!((&before.1, shell.steps(&document)), (&texts(&[]), before.clone()));
}
