//! Integration tests for what the text editor shows when a document is opened at a place in it, by going to a message of the Output window or to an entry of
//! the Error List (OUTPUT-050, ERRORLIST-033): whenever the document is drawn for the first time, the place is in view.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::{VisualTestContext, px, size};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, ErrorListService, OutputService, StateRegistry, to_color};
use rustide_workspace::{EntryPlace, ErrorListEntry, FilePlace, OutputEntry, OutputMessage, Severity, SourcePosition};
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// How many lines the long files of the tests have.
const LINE_COUNT: u32 = 5_000;

/// Returns the text of a file with [`LINE_COUNT`] lines, of which the last has no line break.
fn long_text() -> String {
    let lines: Vec<String> = (1..=LINE_COUNT).map(|line| format!("line {line}")).collect();
    lines.join("\n")
}

/// A command that goes to a place, with the name and the value of its argument.
type WayToGo = (&'static str, &'static str, String);

/// Makes a message and an entry of the Error List that name the character `column` of the line `line` of the file at `path`, both counted from 1, and returns
/// the commands that go there.
///
/// # Errors
///
/// Returns the name that is taken when this fixture has a message already.
fn ways_to(fixture: &EditorFixture, path: &Path, line: u32, column: u32) -> Result<[WayToGo; 2], &'static str> {
    let (output, source) =
        fixture.context.update(|app| Ok::<_, &'static str>((OutputService::register(app, "Build")?, ErrorListService::source(app, "Build")?)))?;
    let place = FilePlace { path: path.to_path_buf(), line, column: Some(column) };
    let message = OutputMessage { severity: Severity::Error, place: Some(place) };
    output.append([OutputEntry { text: "broken".to_owned(), project_number: None, message: Some(message) }]);
    source.add(ErrorListEntry {
        severity: Severity::Error,
        code: None,
        description: "broken".to_owned(),
        project: None,
        place: Some(EntryPlace { path: path.to_path_buf(), start: Some(SourcePosition { line, column: Some(column) }), end: None }),
        tool: None,
        help_address: None,
        explanation: None,
    });
    source.publish();
    fixture.settle();
    fixture.context.executor().advance_clock(Duration::from_secs(1));
    fixture.settle();
    let entries = fixture.context.read(|app| StateRegistry::read(app, "error-list.entries")).unwrap_or_default();
    let entry = entries.pointer("/entries/0/id").map_or_else(String::new, ToString::to_string);
    Ok([("output.go-to-message", "line", "0".to_owned()), ("error-list.open-entry", "entry", entry)])
}

/// Runs the command that goes to a place, and lets what it started settle.
fn go(fixture: &EditorFixture, (command, argument, value): &WayToGo) {
    fixture.run(command, &[(argument, value)]);
}

/// Returns the line of the caret, the first line in view and the last one, all counted from 1.
fn caret_and_view(fixture: &EditorFixture) -> (u64, u64, u64) {
    let state = fixture.state();
    let number = |pointer: &str| state.pointer(pointer).and_then(Value::as_u64).unwrap_or_default();
    let first = number("/firstVisibleLine");
    (number("/caret/line"), first, first + number("/visibleRowCount").saturating_sub(1))
}

/// Checks that the caret of the active document is at the start of the line `line` and that the line is in view. `case` says which check this is.
fn check_in_view(fixture: &EditorFixture, line: u64, case: &str) {
    let (caret, first, last) = caret_and_view(fixture);
    assert_eq!(caret, line, "{case}: the caret is in another line");
    assert!((first..=last).contains(&line), "{case}: line {line} is not in view, but the lines {first} to {last} are");
}

/// Covers OUTPUT-050 and ERRORLIST-033: the file is not open yet. Its first line, one far down and its last one are in view, each also when the window shows
/// another document before.
#[test]
fn go_to_place_when_the_file_is_not_open_yet_should_show_the_line() {
    for way in [0, 1] {
        for line in [1, 2_500, LINE_COUNT] {
            for has_other_document in [false, true] {
                // Arrange
                let mut fixture = EditorFixture::new().expect("the shell can be set up");
                let _window = fixture.open_window();
                let path = fixture.file("Customer.txt", long_text()).expect("the file can be written");
                let ways = ways_to(&fixture, &path, line, 1).expect("nothing else has these names");
                if has_other_document {
                    fixture.open("Other.txt", "another document").expect("the file opens");
                }

                // Act
                go(&fixture, &ways[way]);

                // Assert
                let case = format!("{}, line {line}, after another document: {has_other_document}", ways[way].0);
                assert_eq!(fixture.status(), "ready", "{case}");
                check_in_view(&fixture, u64::from(line), &case);
            }
        }
    }
}

/// Covers OUTPUT-050: a place near the end of a long file does not scroll past the end: the view is full of lines.
#[test]
fn go_to_place_when_the_line_is_the_last_one_should_fill_the_view() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let _window = fixture.open_window();
    let path = fixture.file("Customer.txt", long_text()).expect("the file can be written");
    let [way, _] = ways_to(&fixture, &path, LINE_COUNT, 1).expect("nothing else has these names");

    // Act
    go(&fixture, &way);

    // Assert
    check_in_view(&fixture, u64::from(LINE_COUNT), "the last line");
    let (_, first, last) = caret_and_view(&fixture);
    let row_count = last - first + 1;
    assert!(row_count > 5, "the view has only {row_count} rows");
    assert!(u64::from(LINE_COUNT) - first + 1 >= row_count, "the lines {first} to {last} of {LINE_COUNT} are in view");
}

/// Covers OUTPUT-050: the place is far to the right in a long line, and is in view too.
#[test]
fn go_to_place_when_the_column_is_far_to_the_right_should_show_the_caret() {
    for column in [5, 4_000] {
        // Arrange
        let mut fixture = EditorFixture::new().expect("the shell can be set up");
        let mut window = fixture.open_window();
        let path = fixture.file("Customer.txt", format!("{}{}", "line\n".repeat(200), "x".repeat(5_000))).expect("the file can be written");
        let [way, _] = ways_to(&fixture, &path, 201, column).expect("nothing else has these names");
        window.update(|opened, _| opened.activate_window());

        // Act
        go(&fixture, &way);
        window.run_until_parked();

        // Assert
        check_in_view(&fixture, 201, &format!("column {column}"));
        assert!(is_caret_painted(&mut window), "column {column}: the caret is not in view");
    }
}

/// Returns whether a caret is painted inside the window.
fn is_caret_painted(window: &mut VisualTestContext) -> bool {
    let caret = to_color(Theme::dark().colors.caret);
    window.update(|drawn, _| {
        let width = drawn.viewport_size().width.scale(drawn.scale_factor());
        drawn
            .painted_quads()
            .iter()
            .any(|quad| quad.background.as_solid() == Some(caret) && quad.bounds.left() >= px(0.0).scale(1.0) && quad.bounds.left() < width)
    })
}

/// Starts going to the place of `way` and draws the document while it is still loading, without letting it finish.
fn start_going(fixture: &EditorFixture, (command, argument, value): &WayToGo) {
    let arguments = CommandArguments::default().with(*argument, value.as_str());
    fixture.context.update(|app| CommandDispatcher::run(CommandId::new(command), &arguments, app));
}

/// Covers OUTPUT-050 and ERRORLIST-033: the document is drawn while it loads, which is before it has any line to show, and shows the place once it has loaded.
#[test]
fn go_to_place_when_the_document_is_drawn_while_it_loads_should_show_the_line_afterwards() {
    for way in [0, 1] {
        // Arrange
        let mut fixture = EditorFixture::new().expect("the shell can be set up");
        let mut window = fixture.open_window();
        let path = fixture.file("Customer.txt", long_text()).expect("the file can be written");
        let ways = ways_to(&fixture, &path, 2_500, 1).expect("nothing else has these names");
        start_going(&fixture, &ways[way]);
        window.update(|drawn, _| drawn.refresh());
        let status_while_drawn = fixture.status();

        // Act
        fixture.settle();

        // Assert
        assert_eq!(status_while_drawn, "loading", "{}", ways[way].0);
        check_in_view(&fixture, 2_500, ways[way].0);
    }
}

/// Covers OUTPUT-050: a document that has loaded but was never drawn, because another one is in front of it, shows the place when it comes to the front.
#[test]
fn go_to_place_when_the_document_was_never_drawn_should_show_the_line() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let _window = fixture.open_window();
    let path = fixture.file("Customer.txt", long_text()).expect("the file can be written");
    let other = fixture.file("Other.txt", "another document").expect("the file can be written");
    let [way, _] = ways_to(&fixture, &path, 2_500, 1).expect("nothing else has these names");
    for opened in [&path, &other] {
        start_going(&fixture, &("file.open-file", "path", opened.to_string_lossy().into_owned()));
    }
    fixture.settle();
    let active_before = fixture.active_path().map(PathBuf::from);

    // Act
    go(&fixture, &way);

    // Assert
    assert_eq!(active_before, Some(other), "the document was in front");
    check_in_view(&fixture, 2_500, "behind another document");
}

/// Covers OUTPUT-050 and AGENTS.md rule 61: an agent went to the place before there was a window; the window opens with the place in view.
#[test]
fn open_window_when_a_place_was_gone_to_before_should_show_the_line() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.file("Customer.txt", long_text()).expect("the file can be written");
    let [way, _] = ways_to(&fixture, &path, 2_500, 1).expect("nothing else has these names");
    go(&fixture, &way);

    // Act
    let _window = fixture.open_window();

    // Assert
    check_in_view(&fixture, 2_500, "without a window");
}

/// Covers OUTPUT-050, ERRORLIST-033 and NAVHIST-030: later jumps show their place as the first one did, the same one again after scrolling away too, and a jump
/// to a line that is in view scrolls nothing.
#[test]
fn go_to_place_when_the_document_was_drawn_before_should_show_the_line_again() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let _window = fixture.open_window();
    let path = fixture.file("Customer.txt", long_text()).expect("the file can be written");
    let [way, _] = ways_to(&fixture, &path, 2_500, 1).expect("nothing else has these names");
    go(&fixture, &way);
    check_in_view(&fixture, 2_500, "the first jump");
    let after_the_first = caret_and_view(&fixture);

    // Act
    go(&fixture, &way);
    let after_the_same = caret_and_view(&fixture);
    fixture.run("editor.caret-document-start", &[]);
    let at_the_start = caret_and_view(&fixture);
    go(&fixture, &way);

    // Assert
    assert_eq!(after_the_same, after_the_first, "going to a line in view scrolled");
    assert_eq!((at_the_start.0, at_the_start.1), (1, 1), "the start was not reached");
    check_in_view(&fixture, 2_500, "a later jump");
}

/// Covers OUTPUT-050: what showed the place once does not hold the view: the user scrolls away, and neither a new frame nor another size of the window brings
/// the place back.
#[test]
fn scroll_when_the_document_was_opened_at_a_place_should_leave_the_place() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let mut window = fixture.open_window();
    let path = fixture.file("Customer.txt", long_text()).expect("the file can be written");
    let [way, _] = ways_to(&fixture, &path, 2_500, 1).expect("nothing else has these names");
    go(&fixture, &way);
    let first_at_the_place = caret_and_view(&fixture).1;

    // Act
    for _ in 0..200 {
        fixture.run("editor.scroll-line-down", &[]);
    }
    let first_after_scrolling = caret_and_view(&fixture).1;
    let smaller = size(px(900.0), px(500.0));
    window.simulate_resize(smaller);
    window.update(|drawn, _| drawn.refresh());
    window.run_until_parked();

    // Assert
    assert!(first_at_the_place > 1, "the place was never in view");
    assert_eq!(first_after_scrolling, first_at_the_place + 200);
    assert_eq!(caret_and_view(&fixture).1, first_after_scrolling, "the view jumped back");
}

/// An ordinary opening starts at the top, also right after another file was opened at a place, and a view scrolled before it was first drawn stays where it was
/// scrolled to, although the caret is above it.
#[test]
fn open_file_when_no_place_is_asked_for_should_start_at_the_top_and_keep_what_was_scrolled() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.file("Customer.txt", long_text()).expect("the file can be written");
    let [way, _] = ways_to(&fixture, &path, 2_500, 1).expect("nothing else has these names");
    let scrolled = fixture.open("Scrolled.txt", &long_text()).expect("the file opens");
    for _ in 0..50 {
        fixture.run("editor.scroll-line-down", &[]);
    }
    let _window = fixture.open_window();
    let of_scrolled = caret_and_view(&fixture);
    go(&fixture, &way);

    // Act
    fixture.open("Ordinary.txt", &long_text()).expect("the file opens");

    // Assert
    let of_ordinary = caret_and_view(&fixture);
    assert_eq!((of_scrolled.0, of_scrolled.1), (1, 51), "{}", scrolled.display());
    assert_eq!((of_ordinary.0, of_ordinary.1), (1, 1));
    assert_eq!(fixture.state().get("caret"), Some(&json!({ "line": 1, "character": 1 })));
}
