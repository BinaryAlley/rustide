//! Integration tests for the buttons of two windows with results that are both in view (FINDFILES-073): what they show, and what one click on them does, goes
//! by the window that they are in, whichever was used last.
//!
//! Window 1 has the results of a search for `Total`, filtered and with a selected row, and is kept. Window 2 is that of a search without a match. One of them
//! floats and the other one is docked. Whether a button is drawn as one that can be used is seen by the box around it under the pointer (THEMEDARK-103).
//! Every entry of the state `find-in-files.results-windows` has the `toolbar` of its window, which is read without changing which window was used last.

use std::fs;

use gpui::{App, ClipboardItem, InputEvent as _, Modifiers, MouseMoveEvent, Pixels, Point, VisualTestContext, point, px};
use rustide_commands::CommandOutcome;
use rustide_theme::Theme;
use rustide_user_interface::{FLOAT, to_color};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{NEXT_RESULT, PREVIOUS_RESULT, REFRESH, STOP, many_files, value_at},
    results_window::{COPY, place, searched},
    window_shell::{CLEAR_ALL_FILTERS, FILTER_RESULTS, KEEP_RESULTS, SEARCH_RESULTS, SHOW_RESULTS, WindowShell, bounds_of, button, click, click_at_once},
};

/// The buttons that only a window with results, a filter and a selected row can use.
const FOR_RESULTS: [&str; 4] = [COPY, PREVIOUS_RESULT, NEXT_RESULT, CLEAR_ALL_FILTERS];

/// What the clipboard holds before anything is copied.
const ON_CLIPBOARD: &str = "what was there";

/// The shell with two windows with results in view.
struct TwoWindows {
    /// The shell.
    windows: WindowShell,
    /// The one that floats, by its number.
    floating: u64,
    /// The solution's files.
    files: SolutionOnDisk,
}

impl TwoWindows {
    /// Sets up the two windows as the documentation of this file says. The one with the number `floating` floats, and the one with the number `used_last` was
    /// used last.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    fn new(floating: u64, used_last: u64) -> Result<Self, String> {
        let (windows, files) = searched()?;
        windows.shell.run(SEARCH_RESULTS, &[("text", "Cart.cs")]);
        windows.shell.run(NEXT_RESULT, &[]);
        // The text in the search box alone does not enable Clear All Filters.
        windows.shell.run(FILTER_RESULTS, &[("filter", "open-documents")]);
        windows.shell.run(KEEP_RESULTS, &[]);
        windows.shell.find("nowhere at all", &[]);
        let two = Self { windows, floating, files };
        two.float();
        two.windows.show_results(used_last);
        two.windows.shell.settle();
        two.windows.shell.context.update(|app| app.write_to_clipboard(ClipboardItem::new_string(ON_CLIPBOARD.to_owned())));
        Ok(two)
    }

    /// Makes the window that is to float do so, wide enough for its whole toolbar.
    fn float(&self) {
        let id = self.windows.results_tool_window(self.floating);
        let size = [("x", "50"), ("y", "50"), ("width", "1200"), ("height", "400")];
        let outcome = self.windows.shell.run(FLOAT.as_str(), &[&[("toolWindow", id.as_str())][..], &size].concat());
        assert_eq!(outcome, CommandOutcome::Completed);
    }

    /// Returns the window of the operating system that shows the window with results that has the number `window`. Nothing is activated.
    ///
    /// # Panics
    ///
    /// Panics when nothing floats, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a window that does not float must fail the test that looks for it")]
    fn around(&self, window: u64) -> VisualTestContext {
        let mut main = self.windows.main.clone();
        if window != self.floating {
            return main;
        }
        let main_window = main.update(|shown, _| shown.window_handle());
        let handle = self.windows.shell.context.windows().into_iter().find(|handle| *handle != main_window).expect("no window floats");
        VisualTestContext::from_window(handle, &self.windows.shell.context)
    }

    /// Returns what the field `field` of the state of the results' window says of the window with the number `window`, which is the one used last afterwards.
    fn state_of(&self, window: u64, field: &str) -> Value {
        self.windows.show_results(window);
        self.windows.results_window(field)
    }

    /// Returns the text on the clipboard.
    fn clipboard(&self) -> String {
        self.windows.shell.context.read(App::read_from_clipboard).and_then(|item| item.text()).unwrap_or_default()
    }
}

/// Returns the field `field` of the state of each window with results that is open, in the order of their numbers.
fn of_each_window(windows: &WindowShell, field: &str) -> Vec<Value> {
    windows.results_windows().iter().map(|window| value_at(window, field).clone()).collect()
}

/// Returns what the field `field` of the button of `command` is in the state, for each window with results that is open. It is `None` for a button without it.
fn said_of_button(windows: &WindowShell, command: &str, field: &str) -> Vec<Option<bool>> {
    let field_of = |toolbar: &Value| {
        let control = toolbar.as_array()?.iter().find(|control| value_at(control, "/command") == command)?;
        value_at(control, field).as_bool()
    };
    of_each_window(windows, "/toolbar").iter().map(field_of).collect()
}

/// Returns whether the state says that the button of `command` can be used, for each window with results that is open.
fn stated(windows: &WindowShell, command: &str) -> Vec<Option<bool>> {
    said_of_button(windows, command, "/isEnabled")
}

/// Returns whether the state says that the button of `command` is checked in the window with the number `window`. The windows are numbered from 1 without a
/// gap.
fn is_checked(windows: &WindowShell, window: u64, command: &str) -> bool {
    (1..).zip(said_of_button(windows, command, "/isChecked")).any(|(number, is_checked)| number == window && is_checked == Some(true))
}

/// Moves the pointer in `window` to `position` and lets nothing else happen, so that what runs in the background still runs.
fn point_at(window: &mut VisualTestContext, position: Point<Pixels>) {
    let moved = MouseMoveEvent { position, pressed_button: None, modifiers: Modifiers::none() }.to_platform_input();
    window.update(|pointed, app| {
        pointed.dispatch_event(moved, app);
    });
}

/// Returns whether the button of `command` in `window` is drawn as one that can be used: it gets a box under the pointer, which has a fill of its own for a
/// button that `is_checked` (MAINWIN-052).
fn looks_enabled(window: &mut VisualTestContext, command: &str, is_checked: bool) -> bool {
    let bounds = bounds_of(window, button(command));
    let colors = Theme::dark().colors;
    let fill = to_color(if is_checked { colors.toolbar_checked_hover_fill } else { colors.highlight_fill });
    point_at(window, bounds.center());
    let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    point_at(window, point(px(1.0), px(1.0)));
    let around = bounds.scale(scale_factor);
    quads.iter().any(|quad| quad.background.as_solid() == Some(fill) && around.contains(&quad.bounds.center()))
}

/// Covers FINDFILES-073, THEMEDARK-103 and MAINWIN-052: each window draws its own buttons as those that it can use.
#[test]
fn buttons_when_another_window_was_used_last_should_look_as_their_own_window_allows() {
    for (floating, used_last) in [(2, 1), (2, 2), (1, 1), (1, 2)] {
        // Act
        let two = TwoWindows::new(floating, used_last).expect("the shell can be set up");

        // Assert
        for (window, has_results) in [(1, true), (2, false)] {
            let mut around = two.around(window);
            let look = FOR_RESULTS.map(|command| (command, looks_enabled(&mut around, command, is_checked(&two.windows, window, command))));
            assert_eq!(look, FOR_RESULTS.map(|command| (command, has_results)), "window {window}, {floating} floats, {used_last} was used last");
            let for_all = [REFRESH, KEEP_RESULTS, STOP].map(|command| looks_enabled(&mut around, command, is_checked(&two.windows, window, command)));
            assert_eq!(for_all, [true, true, false], "Refresh, Keep Results and Stop in window {window}, {floating} floats, {used_last} was used last");
        }
    }
}

/// Covers FINDFILES-062, FINDFILES-073 and AGENTS.md rule 61: the state of the windows has the toolbar of each, the same as the window itself has while it is
/// the one used last. Reading it changes nothing.
#[test]
fn results_windows_when_two_are_open_should_have_the_toolbar_of_each() {
    for used_last in [1, 2] {
        // Arrange
        let two = TwoWindows::new(2, used_last).expect("the shell can be set up");

        // Act
        let toolbars = of_each_window(&two.windows, "/toolbar");

        // Assert
        for command in FOR_RESULTS {
            assert_eq!(stated(&two.windows, command), [Some(true), Some(false)], "{command}, {used_last} was used last");
        }
        for (command, is_enabled) in [(REFRESH, true), (KEEP_RESULTS, true), (STOP, false)] {
            assert_eq!(stated(&two.windows, command), [Some(is_enabled); 2], "{command}, {used_last} was used last");
        }
        assert_eq!(of_each_window(&two.windows, "/isUsedLast"), [json!(used_last == 1), json!(used_last == 2)]);
        assert_eq!(toolbars, [1, 2].map(|window| two.state_of(window, "toolbar")), "{used_last} was used last");
    }
}

/// Covers FINDFILES-073: one click on a button of the window that was not used last does at once what that window can do. The other window stays as it is.
#[test]
fn button_when_clicked_once_in_the_window_not_used_last_should_act_there() {
    for (floating, is_activated) in [(1, false), (1, true), (2, false), (2, true)] {
        for command in FOR_RESULTS {
            // Arrange
            let two = TwoWindows::new(floating, 2).expect("the shell can be set up");
            let mut around = two.around(1);
            let caret_before = place(&two.windows);
            if is_activated {
                // As the operating system does before it passes the press on.
                around.update(|activated, _| activated.activate_window());
                around.run_until_parked();
            }

            // Act
            click(&mut around, button(command));
            two.windows.shell.settle();

            // Assert
            let case = format!("{command}, {floating} floats, activated first: {is_activated}");
            let has_moved = place(&two.windows) != caret_before;
            let (has_copied, filter) = (two.clipboard() != ON_CLIPBOARD, two.state_of(1, "searchText"));
            let goes_on = [PREVIOUS_RESULT, NEXT_RESULT].contains(&command);
            assert_eq!((has_moved, has_copied, filter == ""), (goes_on, command == COPY, command == CLEAR_ALL_FILTERS), "{case}");
            assert!(!has_copied || two.clipboard().contains("Total"), "{case}: {}", two.clipboard());
            assert_eq!(two.state_of(2, "description"), "Find all \"nowhere at all\", Entire solution", "{case}");
        }
    }
}

/// Covers FINDFILES-073: a click on a button that its own window cannot use does nothing, although the window that was used last could.
#[test]
fn button_when_its_own_window_cannot_use_it_should_do_nothing_in_the_other_one() {
    for floating in [1, 2] {
        // Arrange
        let two = TwoWindows::new(floating, 1).expect("the shell can be set up");
        let mut around = two.around(2);
        let caret_before = place(&two.windows);

        for command in FOR_RESULTS {
            two.windows.show_results(1);

            // Act
            click(&mut around, button(command));
            two.windows.shell.settle();

            // Assert
            assert_eq!((place(&two.windows), two.clipboard()), (caret_before.clone(), ON_CLIPBOARD.to_owned()), "{command}, {floating} floats");
            assert_eq!(two.state_of(1, "searchText"), "Cart.cs", "{command}, {floating} floats");
        }
    }
}

/// Covers FINDFILES-038 and FINDFILES-073: Refresh and Keep Results act on the window that they are in with one click, whichever was used last.
#[test]
fn refresh_and_keep_results_when_clicked_once_should_act_on_their_own_window() {
    for (floating, window) in [(1, 1), (1, 2), (2, 1), (2, 2)] {
        // Arrange
        let two = TwoWindows::new(floating, 3 - window).expect("the shell can be set up");
        fs::write(two.files.path("Shop/Library/Price.cs"), "Total\nTotal\nnowhere at all\n").expect("the file can be written");
        let kept_before: Vec<bool> = two.windows.titles().into_iter().map(|(_, is_kept)| is_kept).collect();
        let mut around = two.around(window);

        // Act
        click(&mut around, button(REFRESH));
        two.windows.shell.settle();
        two.windows.show_results(3 - window);
        click(&mut around, button(KEEP_RESULTS));
        two.windows.shell.settle();

        // Assert
        let case = format!("window {window}, {floating} floats");
        let kept: Vec<bool> = two.windows.titles().into_iter().map(|(_, is_kept)| is_kept).collect();
        let is_changed: Vec<bool> = kept.iter().zip(&kept_before).map(|(after, before)| after != before).collect();
        assert_eq!(is_changed, [window == 1, window == 2], "Keep Results in {case}");
        let summaries = [1, 2].map(|number| two.state_of(number, "summary").as_str().unwrap_or_default().to_owned());
        let expected = if window == 1 { ["Matching lines: 4 ", "Matching lines: 0 "] } else { ["Matching lines: 3 ", "Matching lines: 1 "] };
        assert!(summaries.iter().zip(expected).all(|(summary, start)| summary.starts_with(start)), "Refresh in {case}: {summaries:?}");
    }
}

/// Covers FINDFILES-021 and FINDFILES-073: while only one window searches, only its Stop can be used, and one click on it ends the search, also when the other
/// window was used last.
#[test]
fn stop_when_only_one_window_searches_should_be_usable_only_there() {
    for (floating, used_last) in [(1, 1), (1, 2), (2, 1), (2, 2)] {
        // Arrange
        let files = many_files(200);
        let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
        windows.shell.find("Price", &[]);
        windows.shell.run(KEEP_RESULTS, &[]);
        windows.shell.find("nowhere at all", &[]);
        let two = TwoWindows { windows, floating, files };
        two.float();
        two.windows.shell.start_finding("Total", &[]);
        two.windows.shell.run_until_something_is_found();
        two.windows.shell.start(SHOW_RESULTS, &[("window", &used_last.to_string())]);
        let status = || value_at(&two.windows.shell.results(), "/search/status").clone();
        let [mut idle, mut searching] = [two.around(1), two.around(2)];

        // Act
        let looks = [looks_enabled(&mut idle, STOP, false), looks_enabled(&mut searching, STOP, false)];
        let said = stated(&two.windows, STOP);
        click_at_once(&mut idle, button(STOP));
        two.windows.shell.start(SHOW_RESULTS, &[("window", "2")]);
        let after_the_wrong_one = status();
        two.windows.shell.start(SHOW_RESULTS, &[("window", &used_last.to_string())]);
        click_at_once(&mut searching, button(STOP));
        two.windows.shell.settle();

        // Assert
        let case = format!("{floating} floats, {used_last} was used last");
        assert_eq!((looks, after_the_wrong_one), ([false, true], json!("running")), "{case}");
        assert_eq!(said, [Some(false), Some(true)], "{case}");
        two.windows.show_results(2);
        assert_eq!(status(), "stopped", "{case}");
        two.windows.show_results(1);
        assert_eq!(status(), "finished", "{case}");
    }
}

/// Covers FINDFILES-073: with five windows kept, Keep Results can be used in each of them, but not in the sixth, whichever was used last.
#[test]
fn keep_results_when_five_windows_are_kept_should_be_usable_in_those_and_not_in_the_sixth() {
    for used_last in [1, 6] {
        // Arrange
        let (windows, files) = searched().expect("the shell can be set up");
        for text in ["Total", "class", "int", "Cart", "1"] {
            windows.shell.find(text, &[]);
            windows.shell.run(KEEP_RESULTS, &[]);
        }
        windows.shell.find("{", &[]);
        let two = TwoWindows { windows, floating: 6, files };
        two.float();
        two.windows.show_results(1);
        two.windows.show_results(used_last);
        let [mut first, mut sixth] = [two.around(1), two.around(6)];

        // Act
        let checked = [1, 6].map(|window| is_checked(&two.windows, window, KEEP_RESULTS));
        let looks = [looks_enabled(&mut first, KEEP_RESULTS, checked[0]), looks_enabled(&mut sixth, KEEP_RESULTS, checked[1])];
        let said = stated(&two.windows, KEEP_RESULTS);
        click(&mut sixth, button(KEEP_RESULTS));
        let after_the_sixth: Vec<bool> = two.windows.titles().into_iter().map(|(_, is_kept)| is_kept).collect();
        two.windows.show_results(used_last);
        click(&mut first, button(KEEP_RESULTS));
        let after_the_first: Vec<bool> = two.windows.titles().into_iter().map(|(_, is_kept)| is_kept).collect();

        // Assert
        assert_eq!((looks, checked), ([true, false], [true, false]), "the first window is kept and the sixth is not, {used_last} was used last");
        assert_eq!(said, [true, true, true, true, true, false].map(Some), "{used_last} was used last");
        assert_eq!(after_the_sixth, [true, true, true, true, true, false], "{used_last} was used last");
        assert_eq!(after_the_first, [false, true, true, true, true, false], "{used_last} was used last");
    }
}
