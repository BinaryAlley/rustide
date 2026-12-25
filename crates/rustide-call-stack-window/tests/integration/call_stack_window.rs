//! Integration tests for the Call Stack as a person uses it (DEBUGRUN-050 to DEBUGRUN-056, DEBUGRUN-110 to DEBUGRUN-119).

use gpui::{Modifiers, MouseButton, ScrollDelta, ScrollEvent, point, px};
use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::call_stack_shell::{CallStackShell, WINDOW, external, frame, list, press_on, press_with};

/// Returns the frames of a program: two of the user's around two of external code, and two more of external code below.
fn frames() -> Vec<Value> {
    vec![frame("Total()", "Cart.cs", 5), external("Invoke()"), external("Call()"), frame("Main()", "Cart.cs", 9), external("Start()"), external("Run()")]
}

/// Covers DEBUGRUN-110 and DEBUGRUN-111: Ctrl+D, C opens the window with its columns, of which that of the marks has no heading, and its toolbar, of which only
/// Show External Code works. The search box is the first control and stands at the left.
#[test]
fn window_when_opened_by_its_shortcut_should_have_the_columns_and_the_toolbar() {
    // Arrange
    let mut shell = CallStackShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run("window.close-tool-window", &[]);
    window.run_until_parked();

    // Act
    window.simulate_keystrokes("ctrl-d c");
    window.run_until_parked();
    let state = shell.state(WINDOW);

    // Assert
    let texts = |field: &str, name: &str| -> Vec<Value> { list(&state, field).iter().map(|item| item.get(name).cloned().unwrap_or_default()).collect() };
    assert_eq!((state.get("isShown"), state.get("message"), list(&state, "rows").len()), (Some(&json!(true)), Some(&Value::Null), 0));
    assert_eq!(
        (texts("columns", "column"), texts("columns", "heading")),
        (vec![json!("mark"), json!("name"), json!("language")], vec![json!(""), json!("Name"), json!("Language")])
    );
    let controls: Vec<Value> = texts("toolbar", "command").into_iter().filter(|command| !command.is_null()).collect();
    let expected = ["call-stack.search", "call-stack.find-previous", "call-stack.find-next", "call-stack.view-all-threads", "call-stack.show-external-code"];
    assert_eq!(controls, expected);
    let implemented: Vec<Value> = list(&state, "toolbar")
        .iter()
        .filter(|control| control.get("isImplemented") == Some(&json!(true)))
        .filter_map(|control| control.get("command").cloned())
        .collect();
    assert_eq!(implemented, ["call-stack.show-external-code"]);
}

/// Covers DEBUGRUN-051 to DEBUGRUN-053: external code is one row for each run of frames, a double click and Enter make a frame the current one, and the arrows
/// say which is the newest and which the current one.
#[test]
fn rows_when_double_clicked_and_with_enter_should_become_the_current_frame() {
    // Arrange
    let (mut shell, _program) = CallStackShell::paused_with(frames()).expect("the program pauses");
    let mut window = shell.open_window();
    let at_first = (shell.rows("name"), shell.rows("mark"), shell.current());

    // Act
    press_on(&mut window, "call-stack-row-2", MouseButton::Left, 1);
    let selected = (shell.rows("isSelected"), shell.current());
    press_on(&mut window, "call-stack-row-2", MouseButton::Left, 2);
    let chosen = (shell.rows("mark"), shell.current());
    window.simulate_keystrokes("home enter");
    window.run_until_parked();

    // Assert
    let names = json!(["Total() Line 5", "[External Code]", "Main() Line 9", "[External Code]"]);
    assert_eq!((json!(at_first.0), json!(at_first.1), at_first.2), (names, json!(["newest frame", "", "", ""]), Some(1)));
    assert_eq!((json!(selected.0), selected.1), (json!([false, false, true, false]), Some(1)));
    assert_eq!((json!(chosen.0), chosen.1), (json!(["newest frame", "", "current frame", ""]), Some(4)));
    assert_eq!((json!(shell.rows("mark")), shell.current()), (json!(["newest frame", "", "", ""]), Some(1)));
}

/// Covers DEBUGRUN-113: a double click and Enter on external code select its row and say in the status bar that nothing can be shown; the current frame stays.
#[test]
fn external_code_when_opened_should_be_selected_and_say_that_there_is_no_source() {
    for opens in [2, 1] {
        // Arrange
        let (mut shell, _program) = CallStackShell::paused_with(frames()).expect("the program pauses");
        let mut window = shell.open_window();
        shell.run("debug.set-current-frame", &[("frame", "4")]);

        // Act
        press_on(&mut window, "call-stack-row-1", MouseButton::Left, 1);
        if opens == 2 {
            press_on(&mut window, "call-stack-row-1", MouseButton::Left, 2);
        } else {
            window.simulate_keystrokes("enter");
            window.run_until_parked();
        }

        // Assert
        assert!(shell.status_bar().contains("knows no source"), "{opens}: {}", shell.status_bar());
        assert_eq!((json!(shell.rows("isSelected")), shell.current()), (json!([false, true, false, false]), Some(4)), "{opens}");
    }
}

/// Covers DEBUGRUN-053 and DEBUGRUN-111: Show External Code lists the frames without a source and stays pressed, the row that was selected stays selected, and
/// a second time it lists one row for them again. The newest frame has its arrow only while it has a row of its own.
#[test]
fn show_external_code_when_pressed_should_list_the_frames_until_it_is_pressed_again() {
    // Arrange
    let mut all = vec![external("Sleep()")];
    all.extend(frames());
    let (mut shell, _program) = CallStackShell::paused_with(all).expect("the program pauses");
    let window = shell.open_window();
    shell.run("call-stack.select-row", &[("frame", "4")]);
    let view = |of: &CallStackShell| {
        let state = of.state(WINDOW);
        let is_pressed = list(&state, "toolbar").iter().any(|control| control.get("isChecked") == Some(&json!(true)));
        (json!(of.rows("name")), json!(of.rows("mark")), json!(of.rows("isSelected")), state.get("showsExternalCode") == Some(&json!(true)) && is_pressed)
    };
    let before = view(&shell);

    // Act
    let switched = shell.run("call-stack.show-external-code", &[]);
    window.run_until_parked();
    let shown = view(&shell);
    shell.run("call-stack.show-external-code", &[]);
    window.run_until_parked();

    // Assert
    let collapsed = json!(["[External Code]", "Total() Line 5", "[External Code]", "Main() Line 9", "[External Code]"]);
    assert_eq!(before, (collapsed, json!(["", "", "", "", ""]), json!([false, false, true, false, false]), false));
    assert_eq!(switched, CommandOutcome::Completed);
    let names = json!(["Sleep()", "Total() Line 5", "Invoke()", "Call()", "Main() Line 9", "Start()", "Run()"]);
    let selected = json!([false, false, true, false, false, false, false]);
    assert_eq!(shown, (names, json!(["newest frame", "", "", "", "", "", ""]), selected, true));
    assert_eq!(view(&shell), before);
}

/// Covers DEBUGRUN-051: a dot stands where a breakpoint is at the call, a hollow one for a breakpoint that is off, and an arrow takes the place of a dot.
#[test]
fn marks_when_breakpoints_are_at_calls_should_be_dots_where_no_arrow_is() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let cart = folder.path().join("Cart.cs");
    let path = cart.to_string_lossy().into_owned();
    let (mut shell, _program) = CallStackShell::paused_with([5, 6, 7].map(|line| frame("Total()", &path, line)).to_vec()).expect("the program pauses");
    let mut window = shell.open_window();

    // Act
    for (line, is_enabled) in [(5, true), (6, true), (7, false)] {
        shell.set_breakpoint(&cart, line, is_enabled);
    }
    window.run_until_parked();
    let dots = shell.rows("mark");
    shell.run("debug.set-current-frame", &[("frame", "2")]);
    window.run_until_parked();

    // Assert
    assert_eq!(json!(dots), json!(["newest frame", "breakpoint", "disabled breakpoint"]));
    assert_eq!(json!(shell.rows("mark")), json!(["newest frame", "current frame", "disabled breakpoint"]));
    let icons = ["icon-next-statement", "icon-current-call", "icon-breakpoint-disabled"].map(|icon| window.debug_bounds(icon).is_some());
    assert_eq!(icons, [true, true, true]);
}

/// Covers DEBUGRUN-110 and THEMEDARK-721: the whole mark is seen in its narrow column.
#[test]
fn mark_when_drawn_should_not_be_cut_off_by_its_column() {
    // Arrange
    let (mut shell, _program) = CallStackShell::paused_with(frames()).expect("the program pauses");

    // Act
    let mut window = shell.open_window();
    let icon = window.debug_bounds("icon-next-statement").expect("the arrow is drawn");
    let row = window.debug_bounds("call-stack-row-0").expect("the row is drawn");
    let heading = window.debug_bounds("call-stack-heading-mark").expect("the heading is drawn");

    // Assert
    assert!(icon.left() >= row.left() && icon.right() <= heading.right(), "{icon:?} {row:?} {heading:?}");
}

/// Covers DEBUGRUN-056 and DEBUGRUN-114: the row below a deep call stack says how many frames it does not list and cannot be selected, a new pause selects
/// nothing, only the rows that can be seen are drawn, and what the debugger refuses stands in place of the rows.
#[test]
fn rows_when_the_call_stack_is_deep_should_end_with_how_many_are_missing() {
    // Arrange
    let deep = (0..1_005).map(|_| frame("Again()", "Cart.cs", 5)).collect();
    let (mut shell, program) = CallStackShell::paused_with(deep).expect("the program pauses");
    let mut window = shell.open_window();
    let on_screen = shell.rows("name").len();

    // Act
    shell.run("call-stack.select-row", &[("frame", "1000")]);
    window.run_until_parked();
    let position = window.debug_bounds("call-stack-rows").expect("the list is drawn").center();
    window.simulate_event(ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.0), px(-1_000.0))), ..ScrollEvent::default() });
    window.run_until_parked();
    let names = shell.rows("name");
    window.simulate_keystrokes("down");
    window.run_until_parked();
    let selected = shell.rows("isSelected");
    shell.fake_adapter.refuse("stackTrace", "the thread is gone");
    shell.pause(&program).expect("the program pauses");
    window.run_until_parked();
    let refused = shell.state(WINDOW);

    // Assert
    assert!(on_screen > 0 && on_screen < 200, "{on_screen} rows are drawn");
    assert_eq!(names.last(), Some(&json!("5 more frames are not listed.")));
    assert_eq!((selected.last(), selected.iter().filter(|is_selected| **is_selected == json!(true)).count()), (Some(&json!(false)), 1));
    assert!(refused.get("message").and_then(Value::as_str).is_some_and(|message| message.contains("the thread is gone")), "{refused}");
    assert_eq!(list(&refused, "rows"), Vec::<Value>::new());
}

/// Covers DEBUGRUN-114: a new pause selects no row, also when it has the same frames.
#[test]
fn selection_when_the_program_pauses_again_should_be_empty() {
    // Arrange
    let (mut shell, program) = CallStackShell::paused_with(frames()).expect("the program pauses");
    let _window = shell.open_window();
    shell.run("call-stack.select-row", &[("frame", "1")]);
    let before = shell.rows("isSelected");

    // Act
    shell.pause(&program).expect("the program pauses again");

    // Assert
    assert_eq!((json!(before), json!(shell.rows("isSelected"))), (json!([true, false, false, false]), json!([false, false, false, false])));
}

/// Covers DEBUGRUN-114: a new pause shows the newest frame at the top, however far down the list was. Within one pause the rows keep their place.
#[test]
fn call_stack_when_paused_anew_should_show_the_newest_frame() {
    // Arrange
    let deep = (0..500).map(|_| frame("Again()", "Cart.cs", 5)).collect();
    let (mut shell, program) = CallStackShell::paused_with(deep).expect("the program pauses");
    let mut window = shell.open_window();
    let first_row = |of: &CallStackShell| of.rows("frame").first().and_then(Value::as_u64);
    let at_first = first_row(&shell);
    let position = window.debug_bounds("call-stack-rows").expect("the list is drawn").center();
    window.simulate_event(ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.0), px(-1_000.0))), ..ScrollEvent::default() });
    window.run_until_parked();
    let scrolled = first_row(&shell);

    // Act
    shell.run("call-stack.show-external-code", &[]);
    window.run_until_parked();
    let within_the_pause = first_row(&shell);
    // While the window is closed the list is not drawn, as it is not between two pauses that follow each other faster than frames.
    shell.run("window.close-tool-window", &[]);
    shell.pause(&program).expect("the program pauses again");
    shell.run("view.call-stack", &[]);
    window.run_until_parked();

    // Assert
    assert_eq!(at_first, Some(1));
    assert!(scrolled > at_first, "{scrolled:?}");
    assert_eq!((within_the_pause, first_row(&shell)), (scrolled, at_first));
}

/// Covers DEBUGRUN-110 with LISTCOL-011: commands move and size the columns, and the marks can be narrower than other columns.
#[test]
fn column_commands_when_run_should_arrange_the_columns() {
    // Arrange
    let mut shell = CallStackShell::new().expect("the shell can be set up");
    let _window = shell.open_window();

    // Act
    let moved = shell.run("call-stack.move-column", &[("column", "language"), ("before", "name")]);
    let sized = shell.run("call-stack.set-column-width", &[("column", "language"), ("width", "200")]);

    // Assert
    let state = shell.state(WINDOW);
    let order: Vec<Value> = list(&state, "columns").iter().filter_map(|column| column.get("column").cloned()).collect();
    assert_eq!((moved, sized), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(order, ["mark", "language", "name"]);
    assert_eq!(state.pointer("/columnWidths/language"), Some(&json!(200)));
}

/// Covers DEBUGRUN-114: Ctrl adds and removes a row, Shift selects up to a row, Ctrl+A selects all, a plain click only its own row, and the current frame
/// stays.
#[test]
fn rows_when_clicked_with_ctrl_and_shift_should_be_selected_as_in_other_lists() {
    // Arrange
    let (mut shell, _program) = CallStackShell::paused_with(frames()).expect("the program pauses");
    let mut window = shell.open_window();
    let mut seen = Vec::new();

    // Act
    for (row, modifiers) in [
        ("call-stack-row-1", Modifiers::none()),
        ("call-stack-row-3", Modifiers::shift()),
        ("call-stack-row-2", Modifiers::control()),
        ("call-stack-row-0", Modifiers::control()),
    ] {
        press_with(&mut window, row, MouseButton::Left, 1, modifiers);
        seen.push(json!(shell.rows("isSelected")));
    }
    window.simulate_keystrokes("ctrl-a");
    window.run_until_parked();
    seen.push(json!(shell.rows("isSelected")));
    press_on(&mut window, "call-stack-row-2", MouseButton::Left, 1);
    seen.push(json!(shell.rows("isSelected")));

    // Assert
    let expected = [
        json!([false, true, false, false]),
        json!([false, true, true, true]),
        json!([false, true, false, true]),
        json!([true, true, false, true]),
        json!([true, true, true, true]),
        json!([false, false, true, false]),
    ];
    assert_eq!((seen.as_slice(), shell.current()), (expected.as_slice(), Some(1)));
}

/// Covers DEBUGRUN-114: several selected rows stay selected when Show External Code changes which rows there are, and a row for several frames stands for its
/// first one. The keys go on from the row that was selected last.
#[test]
fn show_external_code_when_several_rows_are_selected_should_keep_them() {
    // Arrange
    let (mut shell, _program) = CallStackShell::paused_with(frames()).expect("the program pauses");
    let mut window = shell.open_window();
    shell.run("call-stack.select-row", &[("frame", "4")]);
    shell.run("call-stack.select-row", &[("frame", "2"), ("selection", "range")]);

    // Act
    shell.run("call-stack.show-external-code", &[]);
    let shown = shell.rows("isSelected");
    shell.run("call-stack.select-row", &[("frame", "3"), ("selection", "toggle")]);
    shell.run("call-stack.show-external-code", &[]);
    let collapsed = shell.rows("isSelected");
    window.run_until_parked();
    window.simulate_keystrokes("up");
    window.run_until_parked();

    // Assert
    assert_eq!(json!(shown), json!([false, true, false, true, false, false]));
    assert_eq!(json!(collapsed), json!([false, true, true, false]));
    assert_eq!(json!(shell.rows("isSelected")), json!([true, false, false, false]));
}

/// Covers DEBUGRUN-118: a right click selects a row that is not selected and keeps several that are, the menu has its rows in their order, and Switch To Frame
/// makes the frame of the row the current one. Show External Code has a check mark while it is on.
#[test]
fn context_menu_when_opened_on_a_row_should_act_on_the_selected_rows() {
    // Arrange
    let (mut shell, _program) = CallStackShell::paused_with(frames()).expect("the program pauses");
    let mut window = shell.open_window();
    let is_open = |of: &CallStackShell| of.state(WINDOW).get("isContextMenuOpen") == Some(&json!(true));

    // Act
    press_on(&mut window, "call-stack-row-0", MouseButton::Left, 1);
    press_with(&mut window, "call-stack-row-2", MouseButton::Left, 1, Modifiers::control());
    press_on(&mut window, "call-stack-row-0", MouseButton::Right, 1);
    let (kept, opened) = (shell.rows("isSelected"), is_open(&shell));
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    let closed = !is_open(&shell);
    press_on(&mut window, "call-stack-row-1", MouseButton::Right, 1);
    let selected = shell.rows("isSelected");
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    press_on(&mut window, "call-stack-row-2", MouseButton::Right, 1);
    let menu = list(&shell.state(WINDOW), "contextMenu");
    window.simulate_keystrokes("down down down enter");
    window.run_until_parked();
    let current = shell.current();
    shell.run("call-stack.show-external-code", &[]);
    let checked = shell.state(WINDOW).pointer("/contextMenu/5/isChecked").cloned();

    // Assert
    assert_eq!((json!(kept), opened, closed), (json!([true, false, true, false]), true, true));
    assert_eq!(json!(selected), json!([false, true, false, false]));
    let of_menu = |field: &str| menu.iter().map(|row| row.get(field).cloned().unwrap_or_default()).collect::<Value>();
    assert_eq!(of_menu("label"), json!(["Copy", "Select All", null, "Switch To Frame", null, "Show External Code"]));
    assert_eq!(of_menu("shortcut"), json!(["Ctrl+C", "Ctrl+A", null, null, null, null]));
    assert_eq!(of_menu("isEnabled"), json!([true, true, null, true, null, true]));
    assert_eq!(of_menu("isChecked"), json!([null, null, null, null, null, false]));
    assert_eq!((current, checked), (Some(4), Some(json!(true))));
}

/// Covers DEBUGRUN-118: Shift+F10 and the menu key open the menu for what is selected, and Ctrl+C copies it.
#[test]
fn context_menu_when_opened_with_the_keyboard_should_act_on_the_selected_rows() {
    for key in ["shift-f10", "menu"] {
        // Arrange
        let (mut shell, _program) = CallStackShell::paused_with(frames()).expect("the program pauses");
        let mut window = shell.open_window();
        press_on(&mut window, "call-stack-row-2", MouseButton::Left, 1);

        // Act
        window.simulate_keystrokes(key);
        window.run_until_parked();
        let is_open = shell.state(WINDOW).get("isContextMenuOpen").cloned();
        window.simulate_keystrokes("down enter");
        window.run_until_parked();
        let from_menu = shell.clipboard();
        window.simulate_keystrokes("shift-home ctrl-c");
        window.run_until_parked();

        // Assert
        assert_eq!((is_open, from_menu.as_str()), (Some(json!(true)), "Main() Line 9\tC#"), "{key}");
        assert_eq!(shell.clipboard(), "Total() Line 5\tC#\n[External Code]\t\nMain() Line 9\tC#", "{key}");
    }
}

/// Covers DEBUGRUN-119: the headings are dimmed while the program runs, and only then; Show External Code can still be used.
#[test]
fn headings_when_the_program_runs_should_be_dimmed_until_it_pauses() {
    // Arrange
    let mut shell = CallStackShell::new().expect("the shell can be set up");
    let _window = shell.open_window();
    let dimmed = |of: &CallStackShell| of.state(WINDOW).get("areHeadingsDimmed").cloned();
    let without_a_session = dimmed(&shell);

    // Act
    shell.fake_adapter.set_frames(frames());
    let program = shell.begin().expect("the program runs");
    let while_running = dimmed(&shell);
    let switched = shell.run("call-stack.show-external-code", &[]);
    shell.pause(&program).expect("the program pauses");
    let while_paused = dimmed(&shell);
    program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
    let runs_on = shell.wait_until(|waiting| dimmed(waiting) == Some(json!(true)));
    let rows = shell.rows("name");
    program.exit(0);
    let has_ended = shell.wait_until(|waiting| dimmed(waiting) == Some(json!(false)));

    // Assert
    assert_eq!([without_a_session, while_running, while_paused], [false, true, false].map(|is_dimmed| Some(json!(is_dimmed))));
    assert_eq!((switched, runs_on, rows, has_ended), (CommandOutcome::Completed, true, Vec::new(), true));
}
