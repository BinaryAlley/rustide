//! Integration tests for what the Error List's window does while entries arrive, move and go away (ERRORLIST-015, ERRORLIST-031 to ERRORLIST-036,
//! BUILDBASE-004).

use gpui::{Pixels, ScrollDelta, ScrollEvent, TouchPhase, VisualTestContext, point, px};
use rustide_user_interface::SolutionService;
use rustide_workspace::{EarlierEntries, Severity};
use serde_json::json;

use crate::error_list_shell::{ENTRIES_STATE, ErrorListShell, ORDERS, ROWS, bounds_of, click, homeless, is_in_view, located, numbered, press, project_file};

/// Returns how far below the top of the part that the rows scroll in the row of the entry that says `text` is drawn.
fn position_of(shell: &ErrorListShell, window: &mut VisualTestContext, text: &str) -> Pixels {
    bounds_of(window, shell.row_of(text)).top() - bounds_of(window, ROWS).top()
}

/// Turns the mouse wheel over the rows so far that they move up by `distance`.
fn scroll_down(window: &mut VisualTestContext, distance: Pixels) {
    let position = bounds_of(window, ROWS).center();
    window.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.0), -distance)),
        touch_phase: TouchPhase::Moved,
        ..ScrollEvent::default()
    });
    window.run_until_parked();
}

/// Covers ERRORLIST-015: by severity, project, file and line, whatever the order they arrive in, and those without a project or file first.
#[test]
fn rows_when_entries_arrive_in_any_order_should_be_in_the_order_of_the_spec() {
    // Arrange
    let expected = [
        ("homeless error", homeless(Severity::Error, "homeless error")),
        ("Core, A, 2", located(Severity::Error, "Core", "/shop/A.cs", 2, "Core, A, 2")),
        ("Core, A, 10", located(Severity::Error, "Core", "/shop/A.cs", 10, "Core, A, 10")),
        ("Core, B, 1", located(Severity::Error, "Core", "/shop/B.cs", 1, "Core, B, 1")),
        ("Web, A, 1", located(Severity::Error, "Web", "/shop/A.cs", 1, "Web, A, 1")),
        ("Core warning", located(Severity::Warning, "Core", "/shop/A.cs", 1, "Core warning")),
        ("message", homeless(Severity::Message, "message")),
    ];
    let mut shell = ErrorListShell::with_entries([]).expect("the shell can be set up");
    let _window = shell.open_window();

    // Act
    for (_, entry) in expected.iter().rev() {
        shell.publish([entry.clone()]);
    }

    // Assert
    assert_eq!(shell.cells("description"), expected.map(|(text, _)| text));
}

/// Covers ERRORLIST-032: entries that arrive above the selected one neither take its place nor move what is on the screen.
#[test]
fn rows_when_entries_arrive_above_what_is_on_screen_should_keep_their_place() {
    // Arrange
    let mut shell = ErrorListShell::with_entries(numbered(200)).expect("the shell can be set up");
    let mut window = shell.open_window();
    scroll_down(&mut window, px(1_007.0));
    let on_screen = shell.cells("description");
    let chosen = on_screen[on_screen.len() / 2].clone();
    click(&mut window, shell.row_of(&chosen));
    let before = position_of(&shell, &mut window, &chosen);
    let index_before = shell.descriptions().iter().position(|text| *text == chosen);

    // Act
    for batch in 0..4 {
        shell.publish((0..10).map(|index| homeless(Severity::Error, &format!("batch {batch}, {index}"))));

        // Assert
        assert_eq!(position_of(&shell, &mut window, &chosen), before, "batch: {batch}");
        assert_eq!(shell.selected(), [chosen.as_str()], "batch: {batch}");
    }
    let index_after = shell.descriptions().iter().position(|text| *text == chosen);
    assert_eq!(index_after, index_before.map(|index| index + 40), "the entries did not arrive above it");
}

/// Covers ERRORLIST-031 and ERRORLIST-032: entries that go away above keep what is on the screen in its place too.
#[test]
fn rows_when_entries_above_go_away_should_keep_their_place() {
    // Arrange
    let above = (1..=30).map(|line| located(Severity::Error, "Core", ORDERS, line, &format!("old {line}")));
    let mut shell = ErrorListShell::with_entries(above.chain(numbered(200))).expect("the shell can be set up");
    let mut window = shell.open_window();
    scroll_down(&mut window, px(2_000.0));
    let on_screen = shell.cells("description");
    let chosen = on_screen[on_screen.len() / 2].clone();
    let before = position_of(&shell, &mut window, &chosen);

    // Act
    shell.source.begin_run(2);
    shell.source.finish_project(&project_file("Core"), EarlierEntries::Remove);
    shell.publish([]);

    // Assert
    assert!(!shell.descriptions().iter().any(|text| text.starts_with("old")), "the old entries are still there");
    assert_eq!(position_of(&shell, &mut window, &chosen), before);
}

/// Covers ERRORLIST-032: at the very top the view stays there, so the first error of a build is seen as it comes.
#[test]
fn rows_when_the_view_is_at_the_top_should_show_what_arrives_there() {
    // Arrange
    let mut shell = ErrorListShell::with_entries(numbered(200)).expect("the shell can be set up");
    let mut window = shell.open_window();
    let at_top = position_of(&shell, &mut window, "error 1");

    // Act
    shell.publish([homeless(Severity::Error, "new")]);

    // Assert
    assert_eq!(position_of(&shell, &mut window, "new"), at_top);
    assert!(is_in_view(&mut window, shell.row_of("new")));
}

/// Covers ERRORLIST-032: the entry stays selected when its position changes, and the keys go on from where it is now.
#[test]
fn selection_when_the_entry_moves_should_stay_with_it() {
    // Arrange
    let mut shell =
        ErrorListShell::with_entries([homeless(Severity::Warning, "chosen"), homeless(Severity::Message, "below")]).expect("the shell can be set up");
    let mut window = shell.open_window();
    click(&mut window, shell.row_of("chosen"));

    // Act
    shell.publish([homeless(Severity::Error, "above")]);
    let selected = shell.selected();
    press(&mut window, "down");

    // Assert
    assert_eq!((selected, shell.selected()), (vec!["chosen".to_owned()], vec!["below".to_owned()]));
}

/// Covers ERRORLIST-031 and ERRORLIST-061: of several selected entries, those that a build replaced are no longer selected, the others are, and nothing else
/// is in their place.
#[test]
fn selection_when_some_of_its_entries_are_replaced_should_keep_the_others() {
    // Arrange
    let added = [located(Severity::Error, "Core", ORDERS, 1, "old"), located(Severity::Error, "Web", ORDERS, 1, "stays")];
    let mut shell = ErrorListShell::with_entries(added).expect("the shell can be set up");
    let mut window = shell.open_window();
    press(&mut window, "ctrl-a");
    let before = shell.selected();

    // Act
    shell.source.begin_run(2);
    shell.source.add(located(Severity::Error, "Core", ORDERS, 1, "new"));
    shell.source.finish_project(&project_file("Core"), EarlierEntries::Remove);
    shell.publish([]);

    // Assert
    assert_eq!(before, ["old", "stays"]);
    assert_eq!((shell.cells("description"), shell.selected()), (vec!["new".to_owned(), "stays".to_owned()], vec!["stays".to_owned()]));
}

/// Covers ERRORLIST-031: the old entries of a project stay on the screen until it is done.
#[test]
fn rows_when_a_build_runs_should_keep_the_old_entries_until_their_project_is_done() {
    // Arrange
    let added = [located(Severity::Error, "Core", ORDERS, 1, "old error"), located(Severity::Warning, "Core", ORDERS, 2, "old warning")];
    let mut shell = ErrorListShell::with_entries(added).expect("the shell can be set up");
    let _window = shell.open_window();

    // Act
    shell.source.begin_run(2);
    shell.publish([]);
    let running = shell.cells("description");
    shell.source.finish_project(&project_file("Core"), EarlierEntries::KeepWarnings);
    shell.publish([]);

    // Assert
    assert_eq!(running, ["old error", "old warning"]);
    assert_eq!(shell.cells("description"), ["old warning"]);
}

/// Covers ERRORLIST-033: the column Line shows where the code is now.
#[test]
fn line_column_when_lines_are_inserted_above_should_follow_the_code() {
    // Arrange
    let added = [located(Severity::Error, "Shop", ORDERS, 3, "above the edit"), located(Severity::Error, "Shop", ORDERS, 12, "below the edit")];
    let mut shell = ErrorListShell::with_entries(added).expect("the shell can be set up");
    let _window = shell.open_window();
    shell.open_document(ORDERS);
    let before = shell.cells("line");

    // Act
    shell.insert_lines(ORDERS, 5, 4);

    // Assert
    assert_eq!((before, shell.cells("line")), (vec!["3".to_owned(), "12".to_owned()], vec!["3".to_owned(), "16".to_owned()]));
}

/// Covers ERRORLIST-034: the same error reported twice is one row, and from two projects two.
#[test]
fn rows_when_an_error_is_reported_twice_should_show_it_once_for_each_project() {
    // Arrange
    let mut shell = ErrorListShell::with_entries([]).expect("the shell can be set up");
    let _window = shell.open_window();

    // Act
    shell.publish(["Core", "Core", "Web"].map(|project| located(Severity::Error, project, ORDERS, 1, "twice")));

    // Assert
    assert_eq!(shell.cells("project"), ["Core", "Web"]);
}

/// Covers ERRORLIST-036: closing the solution empties the window.
#[test]
fn window_when_the_solution_is_closed_should_show_no_rows_and_no_selection() {
    // Arrange
    let mut shell = ErrorListShell::with_entries(numbered(3)).expect("the shell can be set up");
    let mut window = shell.open_window();
    press(&mut window, "ctrl-a");
    let before = shell.cells("description").len();

    // Act
    shell.context.update(|app| shell.solution.update(app, SolutionService::close));
    shell.settle();

    // Assert
    assert_eq!((before, shell.cells("description").len()), (3, 0));
    assert_eq!(shell.state(ENTRIES_STATE)["entryCount"], json!(0));
    assert_eq!(window.debug_bounds("error-list-row-0"), None);
}

/// Covers BUILDBASE-004: entries that arrive leave the user in the editor.
#[test]
fn focus_when_entries_arrive_should_stay_in_the_document() {
    // Arrange
    let mut shell = ErrorListShell::with_entries([]).expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.open_document(ORDERS);
    window.run_until_parked();
    let before = shell.is_document_focused(&mut window);

    // Act
    shell.publish([homeless(Severity::Error, "error")]);

    // Assert
    assert_eq!(shell.cells("description"), ["error"]);
    assert!(before && shell.is_document_focused(&mut window), "the list took the focus");
}
