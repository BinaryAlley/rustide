//! Integration tests for what the results' window shows while a search or a replacement runs: the moving line and the empty last line (FINDFILES-031,
//! FINDFILES-088). What the tests had to settle are the debug selectors below.

use gpui::{Bounds, Pixels, VisualTestContext, Window, px};
use rustide_commands::CommandOutcome;
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::to_color;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{FIND_ALL, FIND_NEXT, STOP, many_files, value_at},
    replace_shell::REPLACE_ALL,
    window_shell::{ROWS, WindowShell, bounds_of, selector},
};

/// The line that repeats the search, above the list.
pub(crate) const DESCRIPTION: &str = "find-results-description";

/// The line that is there while a search runs.
const LINE: &str = "find-results-progress";

/// The part of it that moves.
const PART: &str = "find-results-progress-part";

/// The same line along the lower edge of the window "Find and Replace".
const WINDOW_LINE: &str = "find-window-progress";

/// The part of that one that moves.
const WINDOW_PART: &str = "find-window-progress-part";

/// What the commands look for, and what a replacement puts there.
const TEXTS: [(&str, &str); 2] = [("text", "Total"), ("newText", "Sum")];

/// More steps than any search of the tests takes.
const MANY_STEPS: usize = 1_000_000;

/// Returns whether `actual` is `expected`, but for rounding.
fn is_about(actual: Pixels, expected: Pixels) -> bool {
    (actual - expected).abs() < px(0.6)
}

/// Returns whether a search or a replacement runs.
fn is_running(windows: &WindowShell) -> bool {
    value_at(&windows.shell.results(), "/search/status") == "running"
}

/// Lets what runs go on piece by piece, also where it waits for a time, until `is_reached` or the end, and returns whether it still runs.
fn go_on_until(windows: &WindowShell, is_reached: impl Fn() -> bool) -> bool {
    for _ in 0..MANY_STEPS {
        if is_reached() || !(windows.shell.step() || windows.shell.waits_for_a_time()) {
            break;
        }
    }
    is_running(windows)
}

/// Returns where the line and its moving part are drawn, or `None` for what is not.
fn drawn(window: &mut VisualTestContext) -> [Option<Bounds<Pixels>>; 2] {
    [LINE, PART].map(|part| window.debug_bounds(part))
}

/// Returns the number of matching lines that the results have so far.
fn count(windows: &WindowShell) -> Value {
    value_at(&windows.shell.results(), "/counts/matchingLines").clone()
}

/// Covers FINDFILES-031, FINDFILES-041 and the measurements: while a search runs, and only then, a line of 2 px lies over the whole width between the line that
/// repeats the search and the headings. The list does not move when it comes and goes, and no frame is asked for any more after the end (AGENTS.md rule 46).
#[test]
fn line_when_a_search_runs_should_lie_directly_above_the_headings() {
    // Arrange
    let files = many_files(200);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut main = windows.main.clone();
    windows.shell.find("Price", &[]);
    let (before, rows_before) = (drawn(&mut main), bounds_of(&mut main, ROWS));
    windows.shell.start_finding("Total", &[]);

    // Act
    windows.shell.run_until_something_is_found();

    // Assert
    assert!(is_running(&windows), "the search was too fast");
    let [description, line, part, heading, rows] =
        [DESCRIPTION, LINE, PART, selector("find-results-heading-code".to_owned()), ROWS].map(|place| bounds_of(&mut main, place));
    assert!(description.center().y < line.top() && is_about(line.bottom(), heading.top()), "{description:?}, {line:?}, {heading:?}");
    assert!(is_about(line.size.height, px(2.0)) && line.size.width >= rows.size.width - px(1.0), "{line:?}, {rows:?}");
    assert!(part.size.width > px(0.0) && part.size.width < line.size.width / 2.0, "{part:?}, {line:?}");
    assert_eq!(rows, rows_before);
    windows.shell.settle();
    assert_eq!((before, drawn(&mut main)), ([None; 2], [None; 2]));
    assert_eq!(bounds_of(&mut main, ROWS), rows_before);
    // The first one can still be from the search.
    let frames = [(); 2].map(|()| main.update(Window::simulate_next_frame));
    assert_eq!(frames[1], 0, "something still moves");
}

/// Covers FINDFILES-031 and the colors measured for it: the moving part has the accent color, the rest of the line is gray.
#[test]
fn line_when_drawn_should_have_the_accent_color_in_its_moving_part() {
    // Arrange
    let files = many_files(200);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut main = windows.main.clone();
    windows.shell.start_finding("Total", &[]);
    windows.shell.run_until_something_is_found();
    // At the beginning of its way the part may still be outside.
    let has_part = |window: &mut VisualTestContext| drawn(window)[1].is_some_and(|part| part.size.width > px(1.0));
    assert!(is_running(&windows) && has_part(&mut main), "no part is drawn");
    let [line, part] = [LINE, PART].map(|place| bounds_of(&mut main, place));

    // Act
    let (quads, scale) = main.update(|window, _| (window.painted_quads(), window.scale_factor()));

    // Assert
    let has_quad = |place: Bounds<Pixels>, color| {
        let place = place.scale(scale);
        let fits = |start: f32, end: f32, wanted_start: f32, wanted_end: f32| (start - wanted_start).abs() < 1.5 && (end - wanted_end).abs() < 1.5;
        quads.iter().filter(|quad| quad.background.as_solid() == Some(to_color(color))).any(|quad| {
            fits(quad.bounds.top().as_f32(), quad.bounds.bottom().as_f32(), place.top().as_f32(), place.bottom().as_f32())
                && fits(quad.bounds.left().as_f32(), quad.bounds.right().as_f32(), place.left().as_f32(), place.right().as_f32())
        })
    };
    assert!(has_quad(line, ThemeColor::rgb(0x70, 0x70, 0x70)), "{line:?}");
    assert!(has_quad(part, Theme::dark().colors.accent), "{part:?}");
}

/// Covers FINDFILES-031: the part moves to the right while time passes. How fast it goes is not said here.
#[test]
fn line_when_time_passes_should_have_its_part_further_to_the_right() {
    // Arrange
    let files = many_files(400);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut main = windows.main.clone();
    windows.shell.start_finding("Total", &[]);
    let start = windows.shell.context.executor().now();
    let mut places = Vec::new();

    // Act
    for _ in 0..MANY_STEPS {
        if !(windows.shell.step() || windows.shell.waits_for_a_time()) || !is_running(&windows) {
            break;
        }
        main.update(Window::simulate_next_frame);
        places.extend(drawn(&mut main)[1].map(|part| part.right()));
    }

    // Assert
    assert!(windows.shell.context.executor().now() > start, "no time passed during the search");
    assert!(places.windows(2).any(|pair| pair[1] > pair[0]), "it stays where it is, drawn {} times", places.len());
}

/// Covers FINDFILES-051 and FINDFILES-088: both are there for a running Replace All too.
#[test]
fn line_when_a_replacement_runs_should_be_there_and_the_last_line_empty() {
    // Arrange
    let files = many_files(50);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut main = windows.main.clone();
    let started = windows.shell.start_replacing(REPLACE_ALL, ("Total", "Sum"), &[]);

    // Act
    let runs = go_on_until(&windows, || count(&windows) != 0);

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. }) && runs, "{started:?}");
    assert_eq!((windows.results_window("summary"), drawn(&mut main).map(|part| part.is_some())), (json!(""), [true; 2]));
    windows.shell.settle();
    let summary = windows.results_window("summary");
    assert!(summary.as_str().is_some_and(|line| line.contains("Replacements: ")), "{summary}");
    assert_eq!(drawn(&mut main), [None; 2]);
}

/// Covers FINDFILES-031: while results are appended, the last line keeps the numbers of the search before, and has those of all results at the end.
#[test]
fn last_line_when_results_are_appended_should_keep_the_numbers_until_the_end() {
    // Arrange
    let files = many_files(200);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut main = windows.main.clone();
    windows.shell.find("Price", &[]);
    let (summary, count_before) = (windows.results_window("summary"), count(&windows));
    windows.shell.start_finding("Total", &[("appendResults", "true")]);

    // Act
    let runs = go_on_until(&windows, || count(&windows) != count_before);

    // Assert
    assert!(runs && count(&windows) != count_before, "nothing was appended while the search ran");
    assert_eq!(windows.results_window("summary"), summary);
    assert!(drawn(&mut main).iter().all(Option::is_some), "the line is not there");
    windows.shell.settle();
    let at_the_end = windows.results_window("summary");
    assert!(at_the_end.as_str().is_some_and(|line| line.starts_with("Matching lines: 600 ")), "{at_the_end}");
}

/// Covers FINDFILES-021 and FINDFILES-031: after Stop the line is gone, and the last line has the numbers so far.
#[test]
fn line_when_the_search_is_stopped_should_go_and_the_numbers_come() {
    // Arrange
    let files = many_files(200);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut main = windows.main.clone();
    windows.shell.start_finding("Total", &[]);
    windows.shell.run_until_something_is_found();
    let during = (windows.results_window("summary"), drawn(&mut main).map(|part| part.is_some()));

    // Act
    windows.shell.run(STOP, &[]);

    // Assert
    assert_eq!(during, (json!(""), [true; 2]));
    let summary = windows.results_window("summary");
    assert!(summary.as_str().is_some_and(|line| line.contains(&format!("Matching lines: {} ", count(&windows)))), "{summary}");
    assert_eq!(drawn(&mut main), [None; 2]);
}

/// Covers FINDFILES-031 and FINDFILES-041: the results are grouped from the start, so that no row that shows moves.
#[test]
fn rows_when_a_search_runs_should_be_grouped_as_they_stay() {
    // Arrange
    let files = many_files(200);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.start_finding("Total", &[]);
    windows.shell.run_until_something_is_found();
    let outline = || -> Vec<[Value; 3]> { windows.rows().iter().map(|row| ["kind", "level", "id"].map(|field| row[field].clone())).collect() };

    // Act
    let during = outline();

    // Assert
    let was_running = is_running(&windows);
    windows.shell.settle();
    let at_the_end = outline();
    assert!(was_running && during.iter().any(|row| row[0] == "group") && during.iter().any(|row| row[0] == "result"), "{during:?}");
    assert_eq!(during.as_slice(), at_the_end.get(..during.len()).unwrap_or_default());
}

/// Covers FINDFILES-031: the line stays until the rows of all results are there, also when the search has ended before that. Stop ends it at a moment that the
/// test can choose.
#[test]
fn line_when_the_rows_are_still_put_together_should_stay_until_they_are_there() {
    // Arrange: so many matching lines that their rows are made in the background.
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Long.txt", "Total\n".repeat(5_000));
    files.add_project("App", &["Shop/App/Long.txt"]);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut main = windows.main.clone();
    windows.shell.choose_setting("find-in-files.list-view", json!(true));
    windows.shell.start_finding("Total", &[]);
    let runs = go_on_until(&windows, || count(&windows) != 0);

    // Act
    windows.shell.start(STOP, &[]);
    let after_the_end = (is_running(&windows), windows.shown().len(), drawn(&mut main).map(|part| part.is_some()), windows.results_window("hasMovingLine"));
    windows.shell.settle();

    // Assert
    assert!(runs, "the search was too fast");
    assert_eq!(after_the_end, (false, 0, [true; 2], json!(true)));
    assert_eq!((drawn(&mut main), windows.results_window("hasMovingLine")), ([None; 2], json!(false)));
    assert!(windows.rows().len() > 1, "{:?}", windows.rows());
}

/// Covers FINDFILES-031: the same line runs along the lower edge of the window "Find and Replace" while a search, a replacement or a find step runs, over its
/// whole width, and goes at the end.
#[test]
fn line_of_the_find_window_when_something_runs_should_be_at_its_lower_edge() {
    for (command, texts) in [(FIND_ALL, &TEXTS[..1]), (REPLACE_ALL, &TEXTS), (FIND_NEXT, &TEXTS[..1])] {
        // Arrange
        let files = many_files(50);
        let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
        let mut find_window = windows.open_find_window();
        let mut line_and_part = || [WINDOW_LINE, WINDOW_PART].map(|part| find_window.debug_bounds(part));
        let before = (line_and_part(), windows.find_window("hasMovingLine"));

        // Act
        let started = windows.shell.start(command, texts);
        let during = (line_and_part(), windows.find_window("hasMovingLine"));
        windows.shell.settle();

        // Assert
        assert!(matches!(started, CommandOutcome::Started { .. }), "{command}: {started:?}");
        assert_eq!(before, ([None; 2], json!(false)), "{command}");
        let ([Some(line), Some(part)], shown) = during else { panic!("{command}: the line is not drawn: {during:?}") };
        assert_eq!(shown, json!(true), "{command}");
        assert!(part.size.width > px(0.0) && part.size.width < line.size.width / 2.0, "{command}: {part:?}, {line:?}");
        assert_eq!((line_and_part(), windows.find_window("hasMovingLine")), ([None; 2], json!(false)), "{command}");
        let size = find_window.update(|window, _| window.viewport_size());
        assert!(is_about(line.bottom(), size.height) || line.bottom() > size.height - px(12.0), "{command}: {line:?} in {size:?}");
        assert!(line.size.width > size.width * 0.9, "{command}: {line:?} in {size:?}");
    }
}
