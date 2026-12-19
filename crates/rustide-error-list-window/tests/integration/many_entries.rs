//! Integration tests for the Error List's window with as many entries as it keeps (ERRORLIST-011, ERRORLIST-040, ERRORLIST-041, BUILDBASE-030). They assert
//! what is drawn and where the work is done, not how long it takes: that is for the performance checks (AGENTS.md rules 41 and 46).

use std::thread;

use gpui::VisualTestContext;
use rustide_user_interface::StateRegistry;
use rustide_workspace::{EarlierEntries, ErrorListEntry, Severity};
use serde_json::{Value, json};

use crate::error_list_shell::{
    ENTRIES_STATE, ErrorListShell, NOTICE, ORDERS, SELECT_ALL, WINDOW_STATE, bounds_of, heading_selector, is_in_view, located, numbered, press, project_file,
    row_selector, text_in,
};

/// How many entries the list keeps (ERRORLIST-041).
const MOST: u32 = 100_000;

/// Returns the shell with the entries `error 1` to `error <count>`, and its window.
fn shell_with(count: u32) -> Result<(ErrorListShell, VisualTestContext), String> {
    let mut shell = ErrorListShell::with_entries(numbered(count))?;
    let window = shell.open_window();
    Ok((shell, window))
}

/// Returns what a frame of `window` is made of: the rows that `shell` says are on the screen, and the number of boxes painted.
fn frame(shell: &ErrorListShell, window: &mut VisualTestContext) -> (usize, usize) {
    (shell.cells("description").len(), window.update(|drawn, _| drawn.painted_quads().len()))
}

/// Covers ERRORLIST-040 and BUILDBASE-030: the frame of 100,000 entries has as many rows and boxes as that of 200, at the top, at the end and with every entry
/// selected.
#[test]
fn window_when_there_are_many_entries_should_lay_out_only_the_rows_in_view() {
    // Arrange
    let (few, mut few_window) = shell_with(200).expect("the shell can be set up");
    let (many, mut many_window) = shell_with(MOST).expect("the shell can be set up");

    for keys in ["home", "end", "ctrl-a"] {
        // Act
        press(&mut few_window, keys);
        press(&mut many_window, keys);

        // Assert
        let expected = frame(&few, &mut few_window);
        assert_eq!(frame(&many, &mut many_window), expected, "keys: {keys}");
        assert!(expected.0 > 1 && expected.0 < 100, "keys: {keys}, rows: {}", expected.0);
    }
    assert_eq!(many_window.debug_bounds(row_selector(50_000)), None, "a row far from what is in view is laid out");
}

/// Covers ERRORLIST-025 and ERRORLIST-040: End shows and selects the last entry, however many there are, and Ctrl+A takes them all.
#[test]
fn press_when_there_are_many_entries_should_reach_the_last_one() {
    // Arrange
    let (shell, mut window) = shell_with(MOST).expect("the shell can be set up");
    let last = usize::try_from(MOST).expect("the number is small") - 1;
    let is_selected = |position: usize| shell.part(position, 1).first().map(|entry| entry["isSelected"].clone());

    // Act
    press(&mut window, "end");
    let is_last_in_view = is_in_view(&mut window, row_selector(last));
    let only_last = [0, last / 2, last].map(is_selected);
    press(&mut window, "ctrl-a");
    let all = [0, last / 2, last].map(is_selected);

    // Assert
    assert!(is_last_in_view, "the last entry is not in view");
    assert_eq!(only_last, [false, false, true].map(|is_expected| Some(json!(is_expected))));
    assert_eq!(all, [true, true, true].map(|is_expected| Some(json!(is_expected))));
}

/// Covers ERRORLIST-040, BUILDBASE-030 and AGENTS.md rule 24: the order is worked out where the entries are published. They can be read in order before the
/// user interface thread did anything at all.
#[test]
fn publish_when_on_another_thread_should_leave_nothing_to_sort_for_the_user_interface() {
    // Arrange
    let mut shell = ErrorListShell::with_entries([]).expect("the shell can be set up");
    let _window = shell.open_window();
    let source = shell.source;
    let added: Vec<ErrorListEntry> = numbered(20_000).collect();

    // Act
    let publishing = thread::spawn(move || {
        for entry in added.into_iter().rev() {
            source.add(entry);
        }
        source.publish();
    });
    publishing.join().expect("publishing does not panic");
    let state = shell.context.read(|app| StateRegistry::read(app, ENTRIES_STATE)).unwrap_or_default();
    shell.context.run_until_parked();
    let drawn = shell.context.read(|app| StateRegistry::read(app, WINDOW_STATE)).unwrap_or_default();

    // Assert
    let lines: Vec<Value> = state["entries"].as_array().into_iter().flatten().map(|entry| entry["line"].clone()).collect();
    assert!(lines.len() > 100, "state: {state}");
    assert_eq!(lines, (1..=lines.len()).map(|line| json!(line)).collect::<Vec<_>>());
    assert_eq!(drawn["rows"][0]["description"], json!("error 1"));
}

/// Covers ERRORLIST-041 and ERRORLIST-011: the least serious entries are left out, the count goes on, and a line above the headings says so.
#[test]
fn notice_when_there_are_more_entries_than_are_kept_should_say_how_many_there_are() {
    // Arrange
    let (shell, mut window) = shell_with(MOST).expect("the shell can be set up");
    let before = (shell.window_state("notice"), window.debug_bounds(NOTICE));
    let warnings = (1..=50).map(|line| located(Severity::Warning, "Shop", ORDERS, line, &format!("warning {line}")));

    // Act
    shell.publish(warnings);

    // Assert
    assert_eq!(before, (Value::Null, None));
    let notice = shell.window_state("notice");
    assert!(notice.as_str().is_some_and(|text| text.contains("100,050")), "notice: {notice}");
    assert_eq!(shell.state(ENTRIES_STATE)["hasLeftOutEntries"], json!(true));
    let texts = ["error-list.toggle-errors", "error-list.toggle-warnings"].map(|command| text_in(&shell.control(command), "text"));
    assert_eq!(texts, ["100,000 Errors", "50 Warnings"]);
    let [line, heading] = [NOTICE, heading_selector("description")].map(|selector| bounds_of(&mut window, selector));
    assert!(line.bottom() <= heading.top(), "the line is not above the headings: {line:?}, {heading:?}");
}

/// Covers ERRORLIST-041: the line goes away with the entries that were too many.
#[test]
fn notice_when_a_later_build_has_fewer_entries_should_go_away() {
    // Arrange
    let (shell, mut window) = shell_with(MOST + 1).expect("the shell can be set up");
    let before = window.debug_bounds(NOTICE).is_some();

    // Act
    shell.source.begin_run(2);
    shell.source.finish_project(&project_file("Shop"), EarlierEntries::Remove);
    shell.publish([]);

    // Assert
    assert!(before, "no line says that an entry was left out");
    assert_eq!((shell.window_state("notice"), window.debug_bounds(NOTICE)), (Value::Null, None));
}

/// Covers ERRORLIST-011: the numbers on the buttons have separators from 10,000 on, and none before.
#[test]
fn button_text_when_there_are_ten_thousand_entries_should_have_a_separator() {
    for (count, expected) in [(9_999, "9999 Errors"), (10_000, "10,000 Errors")] {
        // Arrange, Act
        let shell = ErrorListShell::with_entries(numbered(count)).expect("the shell can be set up");
        let shown = text_in(&shell.control("error-list.toggle-errors"), "text");
        shell.run("error-list.toggle-errors", &[]);

        // Assert
        let hidden = text_in(&shell.control("error-list.toggle-errors"), "text");
        assert_eq!((shown, hidden), (expected.to_owned(), format!("0 of {expected}")), "count: {count}");
    }
}

/// Covers ERRORLIST-040: what is selected among many entries stays selected while more arrive.
#[test]
fn selection_when_everything_is_selected_and_more_arrives_should_not_take_the_new_entries() {
    // Arrange
    let shell = ErrorListShell::with_entries(numbered(5_000)).expect("the shell can be set up");
    shell.run(SELECT_ALL, &[]);

    // Act
    shell.publish([located(Severity::Error, "Core", ORDERS, 1, "new")]);

    // Assert
    let selected: Vec<Value> = [0, 1, 5_000].iter().filter_map(|position| shell.part(*position, 1).first().map(|entry| entry["isSelected"].clone())).collect();
    assert_eq!(shell.descriptions()[0], "new");
    assert_eq!(selected, [json!(false), json!(true), json!(true)]);
}
