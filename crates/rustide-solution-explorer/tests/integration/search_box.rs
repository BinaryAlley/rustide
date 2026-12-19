//! Integration tests for the search box of [`rustide_solution_explorer::SolutionExplorer`] in a real window: typing, when a search starts, the keys, the focus,
//! the mouse, the option list and how the box is painted.

use std::time::Duration;

use gpui::{
    Bounds, ClipboardItem, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, ScaledPixels, ScrollDelta, ScrollEvent, VisualTestContext,
    point, px, size,
};
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::{StateRegistry, to_color};
use serde_json::{Value, json};

use crate::search_shell::{
    BoxLook, CLEAR_SEARCH, Focus, PART_OF_PAUSE, PAUSE, SEARCH_FOR, SOLUTION_ROW, SearchShell, bounds_of, click, look_of, point_at, row_selector, wait,
};

/// The debug selector of the box.
const SEARCH_BOX: &str = "solution-explorer-search-box";

/// The debug selector of the placeholder text.
const PLACEHOLDER: &str = "solution-explorer-search-placeholder";

/// The debug selector of the button at the right end while it is a magnifier.
const MAGNIFIER: &str = "solution-explorer-search-magnifier";

/// The debug selector of the button at the right end while it is a cross.
const CROSS: &str = "solution-explorer-search-clear";

/// The debug selector of the triangle that opens the option list.
const TRIANGLE: &str = "solution-explorer-search-options-button";

/// The debug selector of the open option list.
const OPTION_LIST: &str = "solution-explorer-search-options";

/// The debug selector of the option list's heading.
const OPTION_HEADING: &str = "solution-explorer-search-options-heading";

/// The debug selectors of the two options.
const OPTIONS: [&str; 2] = ["solution-explorer-search-option-0", "solution-explorer-search-option-1"];

/// The debug selector of the tick in the check box of the second option while it is on. The first option cannot be turned on yet.
const EXTERNAL_ITEMS_TICK: &str = "solution-explorer-search-option-1-check";

/// The debug selector of the text shown when nothing matches.
const MESSAGE: &str = "solution-explorer-search-message";

/// The debug selector of the progress line.
const PROGRESS: &str = "solution-explorer-search-progress";

/// How long a search runs before the progress line shows (SESEARCH-068).
const PROGRESS_DELAY: Duration = Duration::from_millis(200);

/// How long the user takes from one letter to the next: less than a tooltip takes to show, though a few letters take longer.
const PAUSE_BETWEEN_LETTERS: Duration = Duration::from_millis(300);

/// Something a user does in a window.
type UserAction = fn(&mut VisualTestContext);

/// Returns the shell with the sample solution loaded, and its window.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn open_shell() -> Result<(SearchShell, VisualTestContext), String> {
    let mut shell = SearchShell::with_solution()?;
    let window = shell.open_window();
    Ok((shell, window))
}

/// Focuses the box, types `text` and lets the search for it finish: with fewer than six characters, Enter starts it (SESEARCH-030).
fn search_by_typing(window: &mut VisualTestContext, text: &str) {
    window.simulate_keystrokes("ctrl-;");
    window.simulate_input(text);
    if text.trim().chars().count() < 6 {
        window.simulate_keystrokes("enter");
    }
    window.run_until_parked();
}

/// Presses the keys `keystrokes`, separated by spaces, and lets nothing else happen yet.
fn press_without_waiting(window: &mut VisualTestContext, keystrokes: &'static str) {
    for keystroke in keystrokes.split(' ').filter_map(|source| Keystroke::parse(source).ok()) {
        window.update(|opened, app| opened.dispatch_keystroke(keystroke, app));
    }
}

/// Returns what the state says about when there will be results, and for which text there are some: `status` and `resultsFor`.
fn progress(shell: &SearchShell) -> (Value, Value) {
    (field(shell, "status"), field(shell, "resultsFor"))
}

/// Rests the pointer on the element with the debug selector `selector` for longer than a tooltip takes to show, and returns whether one shows then.
fn shows_tooltip_after_resting_on(window: &mut VisualTestContext, selector: &'static str) -> bool {
    point_at(window, selector);
    wait(window, PAUSE);
    window.debug_bounds("tooltip").is_some()
}

/// Rests the pointer on each part of the box in turn, and returns those that show a tooltip.
fn parts_with_tooltip(window: &mut VisualTestContext) -> Vec<&'static str> {
    let parts = [SEARCH_BOX, MAGNIFIER, CROSS, TRIANGLE].into_iter().filter(|part| window.debug_bounds(part).is_some()).collect::<Vec<_>>();
    parts.into_iter().filter(|part| shows_tooltip_after_resting_on(window, part)).collect()
}

/// Moves the pointer to the top left corner of the window, away from the Solution Explorer.
fn point_away(window: &mut VisualTestContext) {
    window.simulate_mouse_move(point(px(1.0), px(1.0)), None, Modifiers::none());
    window.run_until_parked();
}

/// Returns the value of `field` in the search's part of the state, or null when there is none.
fn field(shell: &SearchShell, field: &str) -> Value {
    shell.search().get(field).cloned().unwrap_or_default()
}

/// Returns how a box of `fill` and `border` is painted.
fn look(fill: ThemeColor, border: ThemeColor) -> BoxLook {
    BoxLook { fill: Some(to_color(fill)), border: Some(to_color(border)) }
}

/// Covers SESEARCH-002 and SESEARCH-007: the placeholder shows while the box is empty and does not have the focus.
#[test]
fn placeholder_when_the_box_is_focused_or_has_text_should_not_be_drawn() {
    // Arrange
    let (_shell, mut window) = open_shell().expect("the shell can be set up");

    // Act
    let at_rest = window.debug_bounds(PLACEHOLDER).is_some();
    window.simulate_keystrokes("ctrl-;");
    let focused = window.debug_bounds(PLACEHOLDER).is_some();
    window.simulate_input("cust");
    window.simulate_keystrokes("tab");
    window.run_until_parked();
    let with_text = window.debug_bounds(PLACEHOLDER).is_some();

    // Assert
    assert_eq!((at_rest, focused, with_text), (true, false, false));
}

/// Covers SESEARCH-001, SESEARCH-003 and SESEARCH-006: the box is above the tree, with the button and then the triangle at its right end.
#[test]
fn render_when_at_rest_should_place_the_button_and_the_triangle_at_the_right_end_of_the_box() {
    // Arrange
    let (_shell, mut window) = open_shell().expect("the shell can be set up");

    // Act
    let [search_box, placeholder, magnifier, triangle, first_row] =
        [SEARCH_BOX, PLACEHOLDER, MAGNIFIER, TRIANGLE, row_selector(0)].map(|selector| bounds_of(&mut window, selector));

    // Assert
    assert!(search_box.bottom() <= first_row.top(), "the tree is below the box");
    assert!(placeholder.left() >= search_box.left() && placeholder.right() <= magnifier.left(), "the placeholder is at the left");
    assert!(magnifier.left() > search_box.center().x && magnifier.right() <= triangle.left(), "the magnifier comes before the triangle");
    assert!(triangle.right() <= search_box.right(), "the triangle is inside the box");
    assert!(window.debug_bounds(CROSS).is_none(), "nothing is searched, so there is nothing to clear");
}

/// Covers SESEARCH-006, SESEARCH-007, THEMEDARK-011, THEMEDARK-012, THEMEDARK-114 and THEMEDARK-115.
#[test]
fn render_when_the_state_of_the_box_changes_should_paint_the_look_of_the_last_state_that_applies() {
    // Arrange
    let colors: ThemeColors = Theme::dark().colors;
    let (_shell, mut window) = open_shell().expect("the shell can be set up");
    let steps: [(&str, UserAction, BoxLook); 7] = [
        ("empty, not focused", point_away, look(colors.search_box_fill, colors.search_box_border)),
        ("pointer over it", |opened| point_at(opened, SEARCH_BOX), look(colors.search_box_hover_fill, colors.search_box_border)),
        (
            "focused",
            |opened| {
                point_away(opened);
                opened.simulate_keystrokes("ctrl-;");
            },
            look(colors.search_box_focused_fill, colors.search_box_focused_border),
        ),
        ("focused, pointer over it", |opened| point_at(opened, SEARCH_BOX), look(colors.search_box_hover_fill, colors.search_box_border)),
        (
            "with text, not focused",
            |opened| {
                point_away(opened);
                opened.simulate_input("cust");
                opened.simulate_keystrokes("tab");
            },
            look(colors.search_box_with_text_fill, colors.search_box_border),
        ),
        ("focused with text", |opened| opened.simulate_keystrokes("ctrl-;"), look(colors.search_box_focused_fill, colors.search_box_focused_border)),
        ("option list open", |opened| opened.simulate_keystrokes("alt-down"), look(colors.search_box_hover_fill, colors.search_box_border)),
    ];

    for (case, change, expected) in steps {
        // Act
        change(&mut window);
        window.run_until_parked();

        // Assert
        assert_eq!(look_of(&mut window, SEARCH_BOX), expected, "case: {case}");
    }
}

/// Covers SESEARCH-030 and SESEARCH-081: the number of characters in the search text, not of bytes and not counting white space at its ends, decides whether
/// the search waits for Enter, for a second to pass, or for nothing.
#[test]
fn typing_when_the_text_has_a_number_of_characters_should_start_the_search_as_that_number_says() {
    let (on_enter, after_a_second, at_once) = ("waitingForEnter", "waiting", "finished");
    let cases = [
        ("c", on_enter),
        ("cu", on_enter),
        ("cus", on_enter),
        ("cust", after_a_second),
        ("custo", after_a_second),
        ("custom", at_once),
        ("custome", at_once),
        ("\u{e9}\u{e8}\u{ea}", on_enter),
        ("\u{65e5}\u{672c}\u{8a9e}", on_enter),
        ("\u{1f600}\u{1f600}\u{1f600}", on_enter),
        ("\u{65e5}\u{672c}\u{8a9e}\u{6587}", after_a_second),
        ("\u{e9}\u{e8}\u{ea}\u{eb}\u{113}", after_a_second),
        ("\u{e9}\u{e8}\u{ea}\u{eb}\u{113}\u{117}", at_once),
        ("   cus   ", on_enter),
        ("  custo  ", after_a_second),
        ("c us", after_a_second),
        ("a b cd", at_once),
    ];

    for (text, start) in cases {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        let full_tree = shell.rows();
        window.simulate_keystrokes("ctrl-;");

        // Act
        window.simulate_input(text);

        // Assert
        let searched = (json!("finished"), json!(text.trim()));
        let not_searched = (json!(start), Value::Null);
        let typed = (progress(&shell), shell.rows() == full_tree);
        wait(&window, PAUSE * 2);
        let later = progress(&shell);
        assert_eq!(typed, if start == at_once { (searched.clone(), false) } else { (not_searched.clone(), true) }, "{text:?}: just typed");
        assert_eq!(&later, if start == on_enter { &not_searched } else { &searched }, "{text:?}: two seconds later");
        if start == on_enter {
            window.simulate_keystrokes("enter");
            assert_eq!(progress(&shell), searched, "{text:?}: after Enter");
        }
        assert_eq!(field(&shell, "text"), json!(text), "white space stays in the box");
        assert_eq!(shell.focus(&mut window), Focus::SearchBox, "{text:?}: SESEARCH-046: the focus stays where it was");
    }
}

/// Covers SESEARCH-030 and SESEARCH-081: with four or five characters each change starts the second again, and until it ends the tree stays as it is.
#[test]
fn typing_when_the_pause_has_not_passed_since_the_last_change_should_not_search() {
    for (typed, keys, text) in [("cust", "o", "custo"), ("custo", "backspace", "cust")] {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        let full_tree = shell.rows();
        window.simulate_keystrokes("ctrl-;");
        window.simulate_input(typed);
        wait(&window, PART_OF_PAUSE);

        // Act
        window.simulate_keystrokes(keys);
        wait(&window, PART_OF_PAUSE);

        // Assert
        let waiting = (shell.rows(), progress(&shell), field(&shell, "text"));
        wait(&window, PART_OF_PAUSE);
        assert_eq!(waiting, (full_tree, (json!("waiting"), Value::Null), json!(text)), "{text}: longer than a second after {typed}, not after the last change");
        assert_eq!(progress(&shell), (json!("finished"), json!(text)), "{text}");
        assert_eq!(field(&shell, "matchCount"), json!(7), "{text}");
    }
}

/// Covers SESEARCH-030, SESEARCH-031 and SESEARCH-081: the length after a change decides, so a change that crosses a limit ends the wait of the text before it.
#[test]
fn typing_when_a_change_crosses_a_limit_should_go_by_the_new_length_alone() {
    let cases = [
        ("from three to four", "cus", "t", ("waiting", Value::Null), ("finished", json!("cust"))),
        ("from four to three", "cust", "backspace", ("waitingForEnter", Value::Null), ("waitingForEnter", Value::Null)),
        ("from five to six", "custo", "m", ("finished", json!("custom")), ("finished", json!("custom"))),
        ("from six to five", "custom", "backspace", ("waiting", json!("custom")), ("finished", json!("custo"))),
        ("from six to three", "custom", "backspace backspace backspace", ("waitingForEnter", json!("custom")), ("waitingForEnter", json!("custom"))),
        ("from five to none", "custo", "ctrl-a delete", ("idle", Value::Null), ("idle", Value::Null)),
    ];

    for (case, typed, keys, at_once, later) in cases {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        window.simulate_keystrokes("ctrl-;");
        window.simulate_input(typed);
        wait(&window, PART_OF_PAUSE);

        // Act
        window.simulate_keystrokes(keys);

        // Assert
        let changed = progress(&shell);
        wait(&window, PAUSE * 2);
        assert_eq!(changed, (json!(at_once.0), at_once.1), "{case}: right after the change");
        assert_eq!(progress(&shell), (json!(later.0), later.1), "{case}: two seconds later");
    }
}

/// Covers SESEARCH-030 and SESEARCH-021: results stay while a shorter text waits for Enter, which then searches for it.
#[test]
fn enter_when_three_characters_are_left_should_replace_the_results_that_stayed_until_then() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    search_by_typing(&mut window, "helper");
    let results = shell.rows();
    window.simulate_keystrokes("backspace backspace backspace");
    wait(&window, PAUSE * 2);
    let waiting = (shell.rows(), progress(&shell), field(&shell, "text"));

    // Act
    window.simulate_keystrokes("enter");

    // Assert
    assert_eq!(waiting, (results, (json!("waitingForEnter"), json!("helper")), json!("hel")));
    assert_eq!(progress(&shell), (json!("finished"), json!("hel")));
    assert_eq!(shell.rows(), [SOLUTION_ROW, "  Sample.Library", "    [Hel]pers", "      MyCustomer[Hel]per.cs"]);
    assert_eq!(shell.opened(), Vec::<String>::new());
}

/// Covers SESEARCH-030 and SESEARCH-009: what skips the second ends it, so nothing is searched again when it would have passed and what was collapsed since
/// stays collapsed.
#[test]
fn search_when_started_during_the_pause_should_not_start_again_when_the_pause_would_have_ended() {
    let cases: [(&str, UserAction, &str); 3] = [
        ("Enter", |opened| opened.simulate_keystrokes("enter"), "custo"),
        ("the magnifier", |opened| click(opened, MAGNIFIER), "custo"),
        ("a sixth character", |opened| opened.simulate_input("m"), "custom"),
    ];

    for (case, start, text) in cases {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        window.simulate_keystrokes("ctrl-;");
        window.simulate_input("custo");
        wait(&window, PART_OF_PAUSE);

        // Act
        start(&mut window);

        // Assert
        let started = progress(&shell);
        shell.run_on("solution-explorer.collapse-node", "Models");
        let collapsed = shell.rows();
        wait(&window, PAUSE * 2);
        assert_eq!(started, (json!("finished"), json!(text)), "{case}");
        assert_eq!(shell.expansion("Models").as_deref(), Some("collapsed"), "{case}");
        assert_eq!(shell.rows(), collapsed, "{case}");
        assert_eq!(shell.opened(), Vec::<String>::new(), "{case}");
    }
}

/// Covers SESEARCH-030, SESEARCH-065 and SESEARCH-066: of a text typed fast, only the last change leaves results, and the searches before it are stopped
/// instead of going through the whole tree as well.
#[test]
fn typing_when_the_letters_come_fast_in_a_large_solution_should_finish_the_last_search_only() {
    // Arrange
    let names: Vec<String> = (0..12_000).map(|index| format!("Other{index:05}.cs")).collect();
    let files: Vec<&str> = names.iter().map(String::as_str).collect();
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    shell.load.evaluate_project_with("Sample.Library.Tests", &files);
    window.run_until_parked();
    let count_steps = || {
        let mut steps = 0;
        while shell.context.executor().tick() {
            steps += 1;
        }
        steps
    };
    shell.start(SEARCH_FOR, &[("text", "customer")]);
    let steps_of_one_search = count_steps();
    shell.run(CLEAR_SEARCH, &[]);
    window.simulate_keystrokes("ctrl-;");

    // Act
    press_without_waiting(&mut window, "c u s t o");
    for (letter, text) in [("m", "custom"), ("e", "custome"), ("r", "customer")] {
        let shown_before = field(&shell, "resultsFor");
        press_without_waiting(&mut window, letter);
        for _ in 0..3 {
            let shown = field(&shell, "resultsFor");
            assert!(shown == shown_before || shown == json!(text), "{text}: no results of a stopped search: {shown}");
            shell.context.executor().tick();
        }
    }
    let steps = count_steps();

    // Assert
    assert_eq!(progress(&shell), (json!("finished"), json!("customer")));
    assert_eq!(field(&shell, "matchCount"), json!(7));
    let stopped_searches = 2;
    assert!(steps <= steps_of_one_search * 3 / 2 + stopped_searches, "{steps} steps after the last letter, {steps_of_one_search} for one search");
}

/// Covers SESEARCH-030: pasting is a change like typing, and the length of the whole text decides, not of what was pasted.
#[test]
fn paste_when_the_text_has_six_characters_or_more_should_search_at_once() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    window.write_to_clipboard(ClipboardItem::new_string("helper".to_owned()));
    window.simulate_keystrokes("ctrl-;");

    // Act
    window.simulate_keystrokes("ctrl-v");

    // Assert
    let pasted = (progress(&shell), shell.rows());
    window.simulate_keystrokes("ctrl-a");
    window.simulate_input("cust");
    window.write_to_clipboard(ClipboardItem::new_string("om".to_owned()));
    window.simulate_keystrokes("ctrl-v");
    let rows = [SOLUTION_ROW, "  Sample.Library", "    [Helper]s", "      MyCustomer[Helper].cs"].map(str::to_owned).to_vec();
    assert_eq!(pasted, ((json!("finished"), json!("helper")), rows));
    assert_eq!(progress(&shell), (json!("finished"), json!("custom")));
}

/// Covers SESEARCH-031 and SESEARCH-060: deleting the text, or leaving only white space, clears the search at once.
#[test]
fn deleting_when_the_text_is_empty_or_white_space_should_clear_the_search_at_once() {
    for (case, typed, left) in [("deleted", "models", ""), ("white space left", "  models", "  ")] {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        search_by_typing(&mut window, typed);
        let results_for = field(&shell, "resultsFor");

        // Act
        window.simulate_keystrokes("shift-left shift-left shift-left shift-left shift-left shift-left delete");

        // Assert
        assert_eq!(results_for, json!("models"), "case: {case}");
        assert!(shell.rows().contains(&"  Sample.Library.Tests".to_owned()), "case: {case}: the full tree is back: {:?}", shell.rows());
        assert_eq!(progress(&shell), (json!("idle"), Value::Null), "case: {case}");
        assert_eq!(field(&shell, "text"), json!(left), "case: {case}");
        assert_eq!((window.debug_bounds(MAGNIFIER).is_some(), shell.focus(&mut window)), (true, Focus::SearchBox), "case: {case}");
    }
}

/// Covers SESEARCH-031 and SESEARCH-032: the text that was searched for already, white space at its ends aside, is not searched again and waits for nothing, so
/// what is collapsed stays collapsed.
#[test]
fn typing_when_the_search_text_is_the_same_again_should_not_search_again() {
    let cases = [
        ("three characters, one deleted and typed", "cus", "backspace s", "cus"),
        ("five characters, one deleted and typed", "custo", "backspace o", "custo"),
        ("a space at the end of five characters", "custo", "space", "custo "),
        ("a space at the end of many", "customer", "space", "customer "),
        ("a space at the start of many", "customer", "home space", " customer"),
    ];

    for (case, text, keys, expected) in cases {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        search_by_typing(&mut window, text);
        shell.run_on("solution-explorer.collapse-node", "Models");
        let before = shell.rows();

        // Act
        window.simulate_keystrokes(keys);

        // Assert
        let at_once = progress(&shell);
        wait(&window, PAUSE * 2);
        assert_eq!(at_once, (json!("finished"), json!(text)), "case: {case}");
        assert_eq!(progress(&shell), at_once, "case: {case}");
        assert_eq!(shell.rows(), before, "case: {case}");
        assert_eq!(shell.expansion("Models").as_deref(), Some("collapsed"), "case: {case}");
        assert_eq!(field(&shell, "text"), json!(expected), "case: {case}");
    }
}

/// Covers SESEARCH-021: with six characters or more the results are there already and Enter opens the first match, which gets the focus; with fewer, the
/// first Enter searches and the second one opens.
#[test]
fn enter_when_results_for_the_text_are_shown_should_open_the_first_match_and_otherwise_search() {
    for (text, enters_to_search) in [("customer", 0), ("custo", 1), ("cus", 1)] {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        window.simulate_keystrokes("ctrl-;");
        window.simulate_input(text);
        for _ in 0..enters_to_search {
            window.simulate_keystrokes("enter");
        }
        let searched = (field(&shell, "resultsFor"), shell.opened(), shell.focus(&mut window));

        // Act
        window.simulate_keystrokes("enter");
        window.run_until_parked();

        // Assert
        assert_eq!(searched, (json!(text), Vec::new(), Focus::SearchBox), "{text}");
        assert_eq!(shell.opened(), ["Big Customer Notes.txt"], "{text}");
        assert_eq!(shell.focus(&mut window), Focus::Document("Big Customer Notes.txt".to_owned()), "{text}");
        assert_eq!((field(&shell, "text"), field(&shell, "resultsFor")), (json!(text), json!(text)), "{text}: SESEARCH-050: the search stays");
    }
}

/// Covers SESEARCH-021 and the edge case of a first match that is a folder: Enter expands or collapses it and opens nothing.
#[test]
fn enter_when_the_selected_result_is_a_folder_should_collapse_and_expand_it() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    search_by_typing(&mut window, "helper");
    let expanded = shell.expansion("Helpers");

    // Act
    window.simulate_keystrokes("enter");
    let collapsed = shell.expansion("Helpers");
    window.simulate_keystrokes("enter");

    // Assert
    assert_eq!(shell.selected().as_deref(), Some("Helpers"));
    assert_eq!((expanded.as_deref(), collapsed.as_deref()), (Some("expanded"), Some("collapsed")));
    assert_eq!(shell.expansion("Helpers").as_deref(), Some("expanded"));
    assert_eq!(shell.opened(), Vec::<String>::new());
    assert_eq!(shell.focus(&mut window), Focus::SearchBox);
}

/// Covers SESEARCH-021 and SESEARCH-024: with no results, Enter and Down Arrow do nothing.
#[test]
fn enter_and_down_when_nothing_matched_should_do_nothing() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    search_by_typing(&mut window, "invoice");
    let before = shell.state();

    // Act
    window.simulate_keystrokes("enter down");
    window.run_until_parked();

    // Assert
    assert_eq!(field(&shell, "message"), json!("No matching items"));
    assert_eq!(shell.state(), before);
    assert_eq!(shell.opened(), Vec::<String>::new());
    assert_eq!(shell.focus(&mut window), Focus::SearchBox);
}

/// Covers SESEARCH-045: the message is centered across the tree, near its top.
#[test]
fn render_when_nothing_matched_should_center_the_message_below_the_box() {
    // Arrange
    let (_shell, mut window) = open_shell().expect("the shell can be set up");
    let before = window.debug_bounds(MESSAGE).is_some();

    // Act
    search_by_typing(&mut window, "invoice");

    // Assert
    let (message, search_box) = (bounds_of(&mut window, MESSAGE), bounds_of(&mut window, SEARCH_BOX));
    assert!(!before, "nothing was searched");
    assert!(message.top() >= search_box.bottom(), "{message:?} is below {search_box:?}");
    assert!((message.center().x - search_box.center().x).abs() <= px(3.0), "{message:?} is centered under {search_box:?}");
    assert!(window.debug_bounds(row_selector(0)).is_none(), "no row is drawn");
}

/// Covers SESEARCH-022: Esc clears a search and keeps the focus; with the box empty it goes to the active document, or else to the tree.
#[test]
fn escape_when_pressed_in_the_box_should_clear_it_and_then_leave_it() {
    for (has_document, expected) in [(true, Focus::Document("readme.md".to_owned())), (false, Focus::Tree)] {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        shell.run_on("solution-explorer.expand-node", "docs");
        if has_document {
            shell.run_on("solution-explorer.open", "readme.md");
        }
        let full_tree = shell.rows();
        search_by_typing(&mut window, "big");

        // Act
        window.simulate_keystrokes("escape");

        // Assert
        let cleared = (shell.rows(), field(&shell, "text"), field(&shell, "resultsFor"), shell.focus(&mut window));
        window.simulate_keystrokes("escape");
        window.run_until_parked();
        assert_eq!(cleared, (full_tree, json!(""), Value::Null, Focus::SearchBox), "has a document: {has_document}: at once");
        assert_eq!(shell.focus(&mut window), expected, "has a document: {has_document}");
    }
}

/// Covers SESEARCH-022 and SESEARCH-030: Esc also drops text that is still waiting, for Enter or for the second to pass.
#[test]
fn escape_when_the_search_has_not_started_should_empty_the_box_and_never_search() {
    for (text, status) in [("cus", "waitingForEnter"), ("custo", "waiting")] {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        let full_tree = shell.rows();
        window.simulate_keystrokes("ctrl-;");
        window.simulate_input(text);
        let before = field(&shell, "status");

        // Act
        window.simulate_keystrokes("escape");
        wait(&window, PAUSE * 2);

        // Assert
        assert_eq!(before, json!(status), "{text}");
        assert_eq!((field(&shell, "text"), field(&shell, "status")), (json!(""), json!("idle")), "{text}");
        assert_eq!(shell.rows(), full_tree, "{text}");
        assert_eq!(shell.focus(&mut window), Focus::SearchBox, "{text}");
    }
}

/// Covers SESEARCH-023: Esc in the searched tree clears the search and goes to the active document, or stays in the tree.
#[test]
fn escape_when_pressed_in_the_searched_tree_should_clear_the_search() {
    for (has_document, expected) in [(true, Focus::Document("readme.md".to_owned())), (false, Focus::Tree)] {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        if has_document {
            shell.run_on("solution-explorer.expand-node", "docs");
            shell.run_on("solution-explorer.open", "readme.md");
        }
        search_by_typing(&mut window, "customer");
        window.simulate_keystrokes("down");
        let focus_before = shell.focus(&mut window);

        // Act
        window.simulate_keystrokes("escape");
        window.run_until_parked();

        // Assert
        assert_eq!(focus_before, Focus::Tree, "has a document: {has_document}");
        assert_eq!((field(&shell, "text"), field(&shell, "resultsFor")), (json!(""), Value::Null), "has a document: {has_document}");
        assert_eq!(shell.focus(&mut window), expected, "has a document: {has_document}");
    }
}

/// Covers SESEARCH-024, SESEARCH-026 and SESEARCH-046: Down Arrow goes to the first match without moving on, the next one goes to the row below. With the
/// setting of SETREE-034 off, Enter there collapses the project.
#[test]
fn down_when_pressed_in_the_box_should_move_the_focus_to_the_selected_result() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    shell.choose_setting("solution-explorer.open-project-files-with-enter-or-double-click", json!(false));
    search_by_typing(&mut window, "order");

    // Act
    window.simulate_keystrokes("down");
    let first = (shell.focus(&mut window), shell.selected());
    window.simulate_keystrokes("down");
    let second = shell.selected();
    window.simulate_keystrokes("enter");
    window.run_until_parked();

    // Assert
    assert_eq!(first, (Focus::Tree, Some("CustomerOrder.cs".to_owned())));
    assert_eq!(second.as_deref(), Some("Sample.Library"), "the row below it");
    assert_eq!(shell.expansion("Sample.Library").as_deref(), Some("collapsed"), "Enter works as in the full tree");
}

/// Covers SESEARCH-024, SESEARCH-026 and SETREE-034 with the default: Enter on a project found by a search opens its file and leaves the results as they are.
#[test]
fn enter_when_pressed_on_a_project_below_the_result_should_open_the_project_file() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    search_by_typing(&mut window, "order");
    let rows = shell.rows();

    // Act
    window.simulate_keystrokes("down down enter");
    window.run_until_parked();

    // Assert
    assert_eq!(shell.opened(), ["Sample.Library.csproj"]);
    assert_eq!(shell.focus(&mut window), Focus::Document("Sample.Library.csproj".to_owned()));
    assert_eq!(shell.rows(), rows, "Enter works as in the full tree");
}

/// Covers SESEARCH-024: Down Arrow goes to the tree with an empty box too.
#[test]
fn down_when_the_box_is_empty_should_move_the_focus_to_the_tree_and_keep_the_selection() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    shell.run_on("solution-explorer.select-node", "Sample.App");
    window.simulate_keystrokes("ctrl-;");
    let (before, focus_before) = (shell.state(), shell.focus(&mut window));

    // Act
    window.simulate_keystrokes("down");

    // Assert
    assert_eq!((focus_before, shell.focus(&mut window)), (Focus::SearchBox, Focus::Tree));
    assert_eq!(shell.state(), before);
}

/// Covers SESEARCH-025.
#[test]
fn tab_when_pressed_in_the_box_should_move_the_focus_to_the_tree_and_keep_the_search() {
    for keys in ["tab", "shift-tab"] {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        search_by_typing(&mut window, "customer");
        let before = shell.state();

        // Act
        window.simulate_keystrokes(keys);

        // Assert
        assert_eq!(shell.focus(&mut window), Focus::Tree, "{keys}");
        assert_eq!(shell.state(), before, "{keys}");
        assert_eq!(field(&shell, "resultsFor"), json!("customer"), "{keys}");
    }
}

/// Covers SESEARCH-004 and SESEARCH-020: from a document, with Solution Explorer closed or not, Ctrl+; selects all of the box's text.
#[test]
fn search_shortcut_when_the_focus_is_elsewhere_should_focus_the_box_and_select_its_text() {
    for is_closed in [false, true] {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        search_by_typing(&mut window, "customer");
        window.simulate_keystrokes("enter");
        window.run_until_parked();
        if is_closed {
            shell.run("window.close-tool-window", &[("toolWindow", "solution-explorer")]);
        }
        let focus_before = shell.focus(&mut window);

        // Act
        window.simulate_keystrokes("ctrl-;");
        window.run_until_parked();

        // Assert
        let focus = shell.focus(&mut window);
        window.simulate_input("o");
        assert_eq!(focus_before, Focus::Document("Big Customer Notes.txt".to_owned()), "closed: {is_closed}");
        assert_eq!(focus, Focus::SearchBox, "closed: {is_closed}");
        assert_eq!(field(&shell, "text"), json!("o"), "closed: {is_closed}: typing replaces the old text");
    }
}

/// Covers SESEARCH-020: with the focus already in the box, the caret stays where it is.
#[test]
fn search_shortcut_when_the_box_has_the_focus_should_leave_the_caret_where_it_is() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    window.simulate_keystrokes("ctrl-;");
    window.simulate_input("ustomer");
    window.simulate_keystrokes("home");

    // Act
    window.simulate_keystrokes("ctrl-;");
    window.simulate_input("c");

    // Assert
    assert_eq!(field(&shell, "text"), json!("customer"));
}

/// Covers SESEARCH-009: the button is a magnifier until the first search starts, and a cross until the search is cleared.
#[test]
fn search_button_when_a_search_starts_and_is_cleared_should_change_to_a_cross_and_back() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    let shown = |opened: &mut VisualTestContext| (opened.debug_bounds(MAGNIFIER).is_some(), opened.debug_bounds(CROSS).is_some());

    // Act
    window.simulate_keystrokes("ctrl-;");
    window.simulate_input("custo");
    let while_typing_the_first_text = shown(&mut window);
    wait(&window, PAUSE);
    let searched = shown(&mut window);
    window.simulate_keystrokes("backspace");
    let while_changing_the_text = shown(&mut window);
    click(&mut window, CROSS);

    // Assert
    assert_eq!(while_typing_the_first_text, (true, false));
    assert_eq!(searched, (false, true));
    assert_eq!(while_changing_the_text, (false, true));
    assert_eq!(shown(&mut window), (true, false));
    assert_eq!((field(&shell, "text"), field(&shell, "resultsFor")), (json!(""), Value::Null));
    assert_eq!(shell.focus(&mut window), Focus::SearchBox);
}

/// Covers SESEARCH-009 and SESEARCH-030: the magnifier searches for a text of any length without waiting.
#[test]
fn magnifier_when_clicked_should_search_at_once_or_only_focus_an_empty_box() {
    for (text, results_for) in [("c", json!("c")), ("cus", json!("cus")), ("custo", json!("custo")), ("", Value::Null)] {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        if !text.is_empty() {
            window.simulate_keystrokes("ctrl-;");
            window.simulate_input(text);
        }

        // Act
        click(&mut window, MAGNIFIER);

        // Assert
        assert_eq!(field(&shell, "resultsFor"), results_for, "text: {text:?}");
        assert_eq!(shell.focus(&mut window), Focus::SearchBox, "text: {text:?}");
    }
}

/// Covers SESEARCH-010: the box, its button and the triangle each have a tooltip, and the button's follows what it does.
#[test]
fn tooltip_when_the_pointer_rests_on_a_part_of_the_box_should_show_the_text_of_that_part() {
    // Arrange
    let (_shell, mut window) = open_shell().expect("the shell can be set up");
    let tooltip_width = |opened: &mut VisualTestContext, selector: &'static str| {
        point_away(opened);
        wait(opened, PAUSE);
        point_at(opened, selector);
        wait(opened, PAUSE);
        bounds_of(opened, "tooltip").size.width
    };

    // Act
    let search_box = tooltip_width(&mut window, SEARCH_BOX);
    let magnifier = tooltip_width(&mut window, MAGNIFIER);
    let triangle = tooltip_width(&mut window, TRIANGLE);
    search_by_typing(&mut window, "customer");
    let cross = tooltip_width(&mut window, CROSS);

    // Assert
    assert!(magnifier < cross, "\"Search\" is shorter than \"Clear search\"");
    assert!(cross < triangle, "\"Clear search\" is shorter than \"Show search options\"");
    assert!(triangle < search_box, "\"Show search options\" is shorter than \"Type part of a name to search\"");
}

/// Covers SESEARCH-011, SESEARCH-012 and SESEARCH-014: the list opens right under the box, over the tree, with nothing highlighted.
#[test]
fn triangle_when_clicked_should_open_the_option_list_under_the_box_without_moving_the_tree() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    let before = (bounds_of(&mut window, row_selector(0)), shell.rows());

    // Act
    click(&mut window, TRIANGLE);

    // Assert
    let [search_box, list, heading, first, second] =
        [SEARCH_BOX, OPTION_LIST, OPTION_HEADING, OPTIONS[0], OPTIONS[1]].map(|selector| bounds_of(&mut window, selector));
    assert_eq!((bounds_of(&mut window, row_selector(0)), shell.rows()), before, "the tree does not move");
    assert_eq!((list.left(), list.top()), (search_box.left(), search_box.bottom()));
    assert!(list.right() < search_box.right() && list.right() > search_box.center().x, "a little narrower than the box");
    assert!(heading.top() >= list.top() && heading.bottom() <= first.top(), "the heading comes first");
    assert_eq!(first.bottom(), second.top(), "the options are directly under each other");
    assert!(second.bottom() <= list.bottom(), "the options are in the list");
    assert_eq!(shell.focus(&mut window), Focus::SearchBox);
    assert_eq!((field(&shell, "isOptionListOpen"), field(&shell, "highlightedOption")), (json!(true), Value::Null));
}

/// Covers SESEARCH-013, SESEARCH-014, SESEARCH-071, SESEARCH-072 and THEMEDARK-119: choosing an option leaves the list open. The first reports that it is not
/// implemented, the second is turned on.
#[test]
fn option_when_clicked_should_stay_highlighted_and_turn_on_or_report_that_it_is_not_implemented() {
    for (index, label) in ["Search within file contents", "Search within external items"].into_iter().enumerate() {
        // Arrange
        let colors = Theme::dark().colors;
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        search_by_typing(&mut window, "customer");
        let every_row = shell.rows();
        shell.run_on("solution-explorer.collapse-node", "Models");
        let collapsed_rows = shell.rows();
        let status = shell.status();
        click(&mut window, TRIANGLE);

        // Act
        point_at(&mut window, OPTIONS[index]);
        click(&mut window, OPTIONS[index]);
        point_away(&mut window);
        wait(&window, PAUSE * 2);

        // Assert
        let is_external_items = index == 1;
        let is_on = shell.search().pointer(&format!("/options/{index}/isOn")).cloned();
        assert_eq!((field(&shell, "isOptionListOpen"), field(&shell, "highlightedOption")), (json!(true), json!(index)), "{label}");
        assert_eq!(look_of(&mut window, OPTIONS[index]), look(colors.highlight_fill, colors.highlight_border), "{label}");
        assert_ne!(look_of(&mut window, OPTIONS[1 - index]).fill, Some(to_color(colors.highlight_fill)), "{label}: the other one is not highlighted");
        assert_eq!(is_on, Some(json!(is_external_items)), "{label}");
        assert_eq!(shell.rows(), if is_external_items { every_row } else { collapsed_rows }, "{label}: only an option that changed searches again");
        assert_eq!(shell.status().contains(label), !is_external_items, "{label}: {}", shell.status());
        assert_eq!(shell.status() == status, is_external_items, "{label}: {}", shell.status());
    }
}

/// Covers SESEARCH-013, SESEARCH-071 and the check mark of the icons: the check box shows the tick exactly while the option is on, and a click anywhere on the
/// row changes it.
#[test]
fn external_items_option_when_clicked_again_and_again_should_show_its_tick_only_while_it_is_on() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    click(&mut window, TRIANGLE);
    let row = bounds_of(&mut window, OPTIONS[1]);
    let drawn_at_first = window.debug_bounds(EXTERNAL_ITEMS_TICK).is_some();
    let cases = [("the check box", px(12.0), true), ("the label", px(60.0), false), ("the end of the row", row.size.width - px(6.0), true)];

    for (case, distance, is_on) in cases {
        // Act
        window.simulate_click(point(row.left() + distance, row.center().y), Modifiers::none());
        window.run_until_parked();

        // Assert
        let tick = window.debug_bounds(EXTERNAL_ITEMS_TICK);
        assert_eq!(shell.search().pointer("/options/1/isOn"), Some(&json!(is_on)), "case: {case}");
        assert_eq!(tick.is_some(), is_on, "case: {case}");
        assert!(tick.is_none_or(|drawn| row.contains(&drawn.center()) && drawn.center().x < row.left() + px(25.0)), "case: {case}: it is left of the label");
        assert_eq!(field(&shell, "isOptionListOpen"), json!(true), "case: {case}");
    }
    assert!(!drawn_at_first, "the option is off until the user turns it on");
}

/// Covers SESEARCH-013 and SESEARCH-030: the shown search runs again with its own text, not with the one that waits in the box, which goes on waiting.
#[test]
fn external_items_option_when_other_text_waits_should_run_the_shown_search_again() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    search_by_typing(&mut window, "customer");
    let every_row = shell.rows();
    shell.run_on("solution-explorer.collapse-node", "Models");
    window.simulate_keystrokes("ctrl-a");
    window.simulate_input("hel");
    click(&mut window, TRIANGLE);

    // Act
    click(&mut window, OPTIONS[1]);

    // Assert
    assert_eq!(shell.rows(), every_row);
    assert_eq!((field(&shell, "text"), progress(&shell)), (json!("hel"), (json!("waitingForEnter"), json!("customer"))));
    assert_eq!(shell.search().pointer("/options/1/isOn"), Some(&json!(true)));
}

/// Covers SESEARCH-015 and SESEARCH-071.
#[test]
fn option_list_when_used_with_the_keyboard_should_move_the_highlight_and_choose_the_highlighted_option() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    let file_contents = "Search within file contents";
    window.simulate_keystrokes("ctrl-;");
    let steps = [
        ("opening", "alt-down", Value::Null, false, false),
        ("down", "down", json!(0), false, false),
        ("down again", "down", json!(1), false, false),
        ("turning on with Space", "space", json!(1), true, false),
        ("turning off with Enter", "enter", json!(1), false, false),
        ("turning on with Enter", "enter", json!(1), true, false),
        ("up", "up", json!(0), true, false),
        ("choosing with Enter", "enter", json!(0), true, true),
    ];

    for (case, keys, highlighted, is_on, is_reported) in steps {
        // Act
        window.simulate_keystrokes(keys);

        // Assert
        assert_eq!(field(&shell, "isOptionListOpen"), json!(true), "case: {case}");
        assert_eq!(field(&shell, "highlightedOption"), highlighted, "case: {case}");
        assert_eq!(shell.search().pointer("/options/1/isOn"), Some(&json!(is_on)), "case: {case}");
        assert_eq!(shell.search().pointer("/options/0/isOn"), Some(&json!(false)), "case: {case}");
        assert_eq!(shell.status().contains(file_contents), is_reported, "case: {case}: {}", shell.status());
        assert_eq!(field(&shell, "text"), json!(""), "case: {case}: the keys are not typed");
        assert_eq!(shell.focus(&mut window), Focus::SearchBox, "case: {case}");
    }
}

/// Covers SESEARCH-015: with no row highlighted, Space is typed and Enter searches.
#[test]
fn option_list_when_no_option_is_highlighted_should_leave_space_and_enter_to_the_text() {
    for (keys, text, results_for) in [("space", "big ", Value::Null), ("enter", "big", json!("big"))] {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        window.simulate_keystrokes("ctrl-;");
        window.simulate_input("big");
        window.simulate_keystrokes("alt-down");
        let was_open = field(&shell, "isOptionListOpen");

        // Act
        window.simulate_keystrokes(keys);
        window.run_until_parked();

        // Assert
        assert_eq!(was_open, json!(true), "{keys}");
        assert_eq!((field(&shell, "text"), field(&shell, "resultsFor")), (json!(text), results_for), "{keys}");
    }
}

/// Covers SESEARCH-016: what closes the list, and that only typing changes the text.
#[test]
fn option_list_when_the_user_turns_to_something_else_should_close() {
    let cases: [(&str, UserAction, &str); 6] = [
        ("Esc", |window| window.simulate_keystrokes("escape"), "customer"),
        ("Tab", |window| window.simulate_keystrokes("tab"), "customer"),
        ("a click into the box", |window| click(window, SEARCH_BOX), "customer"),
        ("a click into the tree", |window| click(window, row_selector(8)), "customer"),
        ("a second click on the triangle", |window| click(window, TRIANGLE), "customer"),
        ("typing", |window| window.simulate_input(" "), "customer "),
    ];

    for (case, close, text) in cases {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        search_by_typing(&mut window, "customer");
        let rows = shell.rows();
        click(&mut window, TRIANGLE);
        let was_open = window.debug_bounds(OPTION_LIST).is_some();

        // Act
        close(&mut window);
        window.run_until_parked();

        // Assert
        assert!(was_open, "case: {case}");
        assert!(window.debug_bounds(OPTION_LIST).is_none(), "case: {case}");
        assert_eq!(field(&shell, "isOptionListOpen"), json!(false), "case: {case}");
        assert_eq!((shell.rows(), field(&shell, "text")), (rows, json!(text)), "case: {case}");
    }
}

/// Covers SESEARCH-046 and THEMEDARK-122: the first match looks selected without the focus, and like any selected row once the tree has it.
#[test]
fn render_when_the_tree_does_not_have_the_focus_should_paint_the_selected_row_without_a_border() {
    // Arrange
    let colors = Theme::dark().colors;
    let (_shell, mut window) = open_shell().expect("the shell can be set up");
    search_by_typing(&mut window, "customer");
    let first_match = row_selector(2);

    // Act
    let without_focus = look_of(&mut window, first_match);
    window.simulate_keystrokes("down");
    window.run_until_parked();

    // Assert
    assert_eq!(without_focus, look(colors.unfocused_selection_fill, colors.unfocused_selection_fill), "no border");
    assert_eq!(look_of(&mut window, first_match), look(colors.highlight_fill, colors.highlight_border));
}

/// Covers SESEARCH-050: a double-click opens a result and keeps the search with its selection.
#[test]
fn result_when_double_clicked_should_open_and_keep_the_search() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    search_by_typing(&mut window, "customer");
    let rows = shell.rows();
    let position = bounds_of(&mut window, row_selector(7)).center();

    // Act
    for click_count in [1, 2] {
        let (button, modifiers) = (MouseButton::Left, Modifiers::none());
        window.simulate_event(MouseDownEvent { position, button, modifiers, click_count, first_mouse: false });
        window.simulate_event(MouseUpEvent { position, button, modifiers, click_count });
    }
    window.run_until_parked();

    // Assert
    assert_eq!(shell.opened(), ["Customer.cs"]);
    assert_eq!(shell.rows(), rows);
    assert_eq!(shell.selected().as_deref(), Some("Customer.cs"));
    assert_eq!(field(&shell, "text"), json!("customer"));
}

/// Covers SESEARCH-053: the Solution Explorer is the active tool window while its box has the focus, and the keys of a text field work on the text.
#[test]
fn keys_of_the_text_field_when_pressed_in_the_box_should_work_on_the_text_and_not_on_the_tree() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    shell.run_on("solution-explorer.select-node", "Sample.App");
    let (rows, status) = (shell.rows(), shell.status());

    // Act
    window.simulate_keystrokes("ctrl-;");
    window.simulate_input("cus");
    window.simulate_keystrokes("ctrl-a ctrl-c end backspace home delete");

    // Assert
    let docking = shell.context.read(|app| StateRegistry::read(app, "shell.docking")).unwrap_or_default();
    let copied = window.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(docking.get("active"), Some(&json!("solution-explorer")), "docking: {docking}");
    assert_eq!(copied.as_deref(), Some("cus"));
    assert_eq!(field(&shell, "text"), json!("u"));
    assert_eq!((shell.rows(), shell.status()), (rows, status), "no command ran on the tree");
    assert_eq!(shell.selected().as_deref(), Some("Sample.App"));
}

/// Covers SESEARCH-040 and SESEARCH-061: results start at the top, and clearing scrolls the selected item into view.
#[test]
fn render_when_results_replace_a_scrolled_tree_should_start_at_the_top_and_come_back_to_the_selected_item() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    let names: Vec<String> = (0..300).map(|index| format!("Invoice{index:03}.cs")).collect();
    shell.load.evaluate_project_with("Sample.Library", &names.iter().map(String::as_str).collect::<Vec<_>>());
    window.simulate_resize(size(px(900.0), px(500.0)));
    window.run_until_parked();
    shell.run_on("solution-explorer.expand-node", "Sample.Library");
    let position = bounds_of(&mut window, row_selector(0)).center();
    window.simulate_event(ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.0), px(-2_000.0))), ..ScrollEvent::default() });
    window.run_until_parked();
    let is_scrolled = window.debug_bounds(row_selector(0)).is_none();

    // Act
    search_by_typing(&mut window, "invoice");
    let results_start_at_the_top = window.debug_bounds(row_selector(0)).is_some();
    shell.run_on("solution-explorer.select-node", "Invoice250.cs");
    window.simulate_keystrokes("escape");
    window.run_until_parked();

    // Assert
    let index = shell.rows().iter().position(|row| row == "    Invoice250.cs").expect("the project is still expanded");
    assert!(is_scrolled, "the first row was scrolled out of view");
    assert!(results_start_at_the_top);
    assert_eq!(shell.selected().as_deref(), Some("Invoice250.cs"));
    assert!(window.debug_bounds(row_selector(index)).is_some(), "the selected row is in view");
}

/// Covers SESEARCH-068: only a search that takes longer than 0.2 s shows the progress line, at the bottom edge of the box, until it has finished.
#[test]
fn progress_line_when_a_search_takes_longer_than_the_delay_should_show_until_it_has_finished() {
    let names: Vec<String> = (0..400).map(|index| format!("Invoice{index:03}.cs")).collect();
    let files: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut is_shown_while_running = false;
    for (seed, steps_before, delay, can_show) in (0..12).flat_map(|seed| [(seed, seed % 4, PROGRESS_DELAY, true), (seed, seed % 4, PROGRESS_DELAY / 2, false)])
    {
        // Arrange
        let mut shell = SearchShell::with_seed(seed).expect("the shell can be set up");
        shell.open_solution();
        shell.load.finish_everything();
        shell.load.evaluate_project_with("Sample.Library", &files);
        let mut window = shell.open_window();
        let search_box = bounds_of(&mut window, SEARCH_BOX);

        // Act
        shell.start(SEARCH_FOR, &[("text", "invoice")]);
        for _ in 0..steps_before {
            shell.context.executor().tick();
        }
        let is_shown_at_once = window.debug_bounds(PROGRESS).is_some();
        shell.context.dispatcher.scheduler().clock().advance(delay);

        // Assert
        assert!(!is_shown_at_once, "seed {seed}: the search has only just started");
        while shell.context.executor().tick() {
            let Some(line) = window.debug_bounds(PROGRESS) else { continue };
            assert!(can_show, "seed {seed}: the search has run for {delay:?} only");
            assert_eq!(field(&shell, "status"), json!("running"), "seed {seed}");
            assert!(line.top() > search_box.center().y && line.bottom() <= search_box.bottom(), "at the bottom edge: {line:?}");
            assert!(line.size.width < search_box.size.width, "a short line: {line:?}");
            is_shown_while_running = true;
        }
        assert!(window.debug_bounds(PROGRESS).is_none(), "seed {seed}: the search has finished");
    }
    assert!(is_shown_while_running, "a search that was still running after the delay showed the line");
}

/// Covers SESEARCH-043 and THEMEDARK-118: the box behind the matching letters is nearly as tall as the row, on every match and on no parent.
#[test]
fn render_when_rows_match_should_paint_a_highlight_inside_each_matching_row() {
    // Arrange
    let fill = to_color(Theme::dark().colors.search_match_fill);
    let (_shell, mut window) = open_shell().expect("the shell can be set up");

    // Act
    search_by_typing(&mut window, "helper");

    // Assert
    let rows = [0, 1, 2, 3].map(|index| bounds_of(&mut window, row_selector(index)));
    let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let highlights: Vec<_> = quads.iter().filter(|quad| quad.background.as_solid() == Some(fill)).map(|quad| quad.bounds).collect();
    let count_in = |row: Bounds<Pixels>| highlights.iter().filter(|highlight| row.scale(scale_factor).contains(&highlight.center())).count();
    assert_eq!(rows.map(count_in), [0, 0, 1, 1], "the solution and the project only lead to the matches: {highlights:?}");
    let row_height = f32::from(rows[0].size.height) * scale_factor;
    let is_as_tall_as_the_text =
        |highlight: &Bounds<ScaledPixels>| highlight.size.height.as_f32() < row_height && highlight.size.height.as_f32() > row_height / 2.0;
    assert!(highlights.iter().all(is_as_tall_as_the_text), "a row is {row_height} tall: {highlights:?}");
}

/// Covers SESEARCH-058: without a solution the box takes text and searches nothing.
#[test]
fn typing_when_no_solution_is_open_should_keep_the_text_and_search_nothing() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    window.simulate_keystrokes("ctrl-;");
    window.simulate_input("customer");
    wait(&window, PAUSE);

    // Assert
    assert_eq!((field(&shell, "text"), field(&shell, "resultsFor")), (json!("customer"), Value::Null));
    assert!(window.debug_bounds(MESSAGE).is_none(), "nothing was searched");
}

/// Covers SESEARCH-015: the highlight stops at the first and the last option.
#[test]
fn option_list_when_the_highlight_is_at_an_end_should_keep_it_there() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    window.simulate_keystrokes("ctrl-; alt-down");
    let steps = [("down", 0), ("up", 0), ("down", 1), ("down", 1), ("up", 0)];

    for (index, (keys, highlighted)) in steps.into_iter().enumerate() {
        // Act
        window.simulate_keystrokes(keys);

        // Assert
        assert_eq!(field(&shell, "highlightedOption"), json!(highlighted), "step {index}: {keys}");
    }
}

/// Covers SESEARCH-066 and SESEARCH-081: a shorter text typed while a search runs waits as its length says, and the search goes on meanwhile.
#[test]
fn typing_when_a_search_runs_should_say_what_the_new_text_waits_for_and_let_the_search_finish() {
    for (keys, status, text, after_the_pause) in [("ctrl-a c u s", "waitingForEnter", "cus", "customer"), ("ctrl-a c u s t", "waiting", "cust", "cust")] {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        window.simulate_keystrokes("ctrl-;");
        shell.start(SEARCH_FOR, &[("text", "customer")]);
        let before = field(&shell, "status");

        // Act
        press_without_waiting(&mut window, keys);

        // Assert
        let waiting = (progress(&shell), field(&shell, "text"));
        window.run_until_parked();
        let finished_meanwhile = progress(&shell);
        wait(&window, PAUSE);
        assert_eq!((before, waiting), (json!("running"), ((json!(status), Value::Null), json!(text))), "{text}");
        assert_eq!(finished_meanwhile, (json!(status), json!("customer")), "{text}: the search that ran was not stopped");
        assert_eq!(field(&shell, "resultsFor"), json!(after_the_pause), "{text}: a second later");
    }
}

/// Covers SESEARCH-021 and SESEARCH-030: Enter right after the last letter, while the search that letter started runs, neither searches again nor opens
/// anything. Once the results are there, Enter opens the first match.
#[test]
fn enter_when_typing_has_started_a_search_that_still_runs_should_do_nothing() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    window.simulate_keystrokes("ctrl-;");
    press_without_waiting(&mut window, "c u s t o m");
    let before = field(&shell, "status");

    // Act
    press_without_waiting(&mut window, "enter");

    // Assert
    let after_enter = (field(&shell, "status"), shell.opened());
    window.run_until_parked();
    let finished = (progress(&shell), shell.opened(), shell.focus(&mut window));
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    assert_eq!((before, after_enter), (json!("running"), (json!("running"), Vec::new())));
    assert_eq!(finished, ((json!("finished"), json!("custom")), Vec::new(), Focus::SearchBox));
    assert_eq!(shell.opened(), ["Big Customer Notes.txt"]);
}

/// Covers SESEARCH-010 and MAINWIN-042: a press on a part of the box takes a tooltip away that shows or is about to, and none comes back until the pointer has
/// left the box and rested there again.
#[test]
fn tooltip_when_a_part_of_the_box_is_pressed_should_stay_away_until_the_pointer_comes_back() {
    for (pressed, is_showing) in [SEARCH_BOX, MAGNIFIER, CROSS, TRIANGLE].into_iter().flat_map(|part| [(part, false), (part, true)]) {
        // Arrange
        let (_shell, mut window) = open_shell().expect("the shell can be set up");
        if pressed == CROSS {
            search_by_typing(&mut window, "customer");
        }
        point_away(&mut window);
        point_at(&mut window, pressed);
        if is_showing {
            wait(&window, PAUSE);
        }
        let shown_before = window.debug_bounds("tooltip").is_some();
        let position = bounds_of(&mut window, pressed).center();

        // Act
        window.simulate_mouse_down(position, MouseButton::Left, Modifiers::none());
        window.run_until_parked();
        let right_after_press = window.debug_bounds("tooltip").is_some();
        wait(&window, PAUSE);
        let while_held = window.debug_bounds("tooltip").is_some();
        window.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
        wait(&window, PAUSE);
        let after_release = window.debug_bounds("tooltip").is_some();
        let mut inside = parts_with_tooltip(&mut window);
        if window.debug_bounds(OPTION_LIST).is_some() {
            window.simulate_keystrokes("escape");
            inside.extend(parts_with_tooltip(&mut window));
        }
        point_away(&mut window);
        let after_coming_back = shows_tooltip_after_resting_on(&mut window, SEARCH_BOX);

        // Assert
        let case = format!("{pressed}, showing: {is_showing}");
        assert_eq!(shown_before, is_showing, "{case}: before the press");
        assert_eq!((right_after_press, while_held, after_release), (false, false, false), "{case}: after the press, while held and after the release");
        assert_eq!(inside, Vec::<&str>::new(), "{case}: the pointer has not left the box since the press");
        assert!(after_coming_back, "{case}: the pointer came back and rested");
    }
}

/// Covers SESEARCH-010: while the option list is open no part of the box shows a tooltip, also when the list was opened with the keyboard.
#[test]
fn tooltip_when_the_option_list_is_open_should_not_show() {
    // Arrange
    let (_shell, mut window) = open_shell().expect("the shell can be set up");
    let shown_before = shows_tooltip_after_resting_on(&mut window, SEARCH_BOX);

    // Act
    window.simulate_keystrokes("ctrl-; alt-down");

    // Assert
    let when_opened = (window.debug_bounds(OPTION_LIST).is_some(), window.debug_bounds("tooltip").is_some());
    let while_open = parts_with_tooltip(&mut window);
    point_away(&mut window);
    let after_coming_back = shows_tooltip_after_resting_on(&mut window, SEARCH_BOX);
    window.simulate_keystrokes("escape");
    point_away(&mut window);
    assert!(shown_before, "the tooltip showed before the list opened");
    assert_eq!(when_opened, (true, false));
    assert_eq!((while_open, after_coming_back), (Vec::new(), false), "the list is still open");
    assert!(shows_tooltip_after_resting_on(&mut window, SEARCH_BOX), "the list is closed");
}

/// Covers SESEARCH-010: typing takes a tooltip away that shows, and none shows while the letters come, though the pointer rests on the box all the time.
#[test]
fn tooltip_when_the_user_types_should_not_show() {
    for is_showing in [false, true] {
        // Arrange
        let (_shell, mut window) = open_shell().expect("the shell can be set up");
        window.simulate_keystrokes("ctrl-;");
        point_at(&mut window, SEARCH_BOX);
        if is_showing {
            wait(&window, PAUSE);
        }
        let shown_before = window.debug_bounds("tooltip").is_some();
        let mut shown = Vec::new();

        // Act
        for letter in ["c", "u", "s", "t", "o", "m"] {
            window.simulate_input(letter);
            shown.push(window.debug_bounds("tooltip").is_some());
            wait(&window, PAUSE_BETWEEN_LETTERS);
            shown.push(window.debug_bounds("tooltip").is_some());
        }

        // Assert
        point_away(&mut window);
        assert_eq!(shown_before, is_showing);
        assert_eq!(shown, [false; 12], "showing: {is_showing}");
        assert!(shows_tooltip_after_resting_on(&mut window, SEARCH_BOX), "showing: {is_showing}: the pointer came back and rested");
    }
}

/// Covers SESEARCH-053 and SESEARCH-009: a press in the box activates the Solution Explorer, and beside the text it focuses the box as well.
#[test]
fn box_when_clicked_should_activate_the_solution_explorer_and_take_the_focus() {
    for selector in [SEARCH_BOX, MAGNIFIER, TRIANGLE] {
        // Arrange
        let (shell, mut window) = open_shell().expect("the shell can be set up");
        shell.run_on("solution-explorer.expand-node", "docs");
        shell.run_on("solution-explorer.open", "readme.md");
        let history = |opened: &SearchShell| opened.context.read(|app| StateRegistry::read(app, "shell.navigation-history")).unwrap_or_default();
        let focus_before = shell.focus(&mut window);
        let places_before = history(&shell);

        // Act
        click(&mut window, selector);

        // Assert
        assert_eq!(focus_before, Focus::Document("readme.md".to_owned()), "{selector}");
        assert_eq!(shell.focus(&mut window), Focus::SearchBox, "{selector}");
        assert_ne!(history(&shell), places_before, "{selector}: working in the tool window is a place of its own (NAVHIST-024)");
    }
}

/// Covers SESEARCH-021: a search that runs is not started again by Enter, and nothing is opened.
#[test]
fn enter_when_the_search_runs_should_do_nothing() {
    // Arrange
    let (shell, mut window) = open_shell().expect("the shell can be set up");
    window.simulate_keystrokes("ctrl-;");
    shell.start(SEARCH_FOR, &[("text", "customer")]);

    // Act
    window.simulate_keystrokes("enter");

    // Assert
    window.run_until_parked();
    assert_eq!((field(&shell, "resultsFor"), shell.opened()), (json!("customer"), Vec::new()));
    assert_eq!(shell.focus(&mut window), Focus::SearchBox);
}

/// Covers SESEARCH-010: after typing or closing the option list no tooltip comes back while the pointer stays on the box, however long it rests, until it has
/// left the box and rests there again.
#[test]
fn tooltip_when_the_pointer_stays_after_typing_or_closing_the_list_should_stay_away_until_the_pointer_comes_back() {
    let actions: [(&str, UserAction); 5] = [
        ("typing", |window| window.simulate_input("c")),
        ("typing a text that is searched for at once", |window| window.simulate_input("customer")),
        ("deleting", |window| window.simulate_keystrokes("x backspace")),
        ("closing the list with Esc", |window| window.simulate_keystrokes("alt-down escape")),
        ("closing the list by typing", |window| window.simulate_keystrokes("alt-down x")),
    ];
    for (case, act) in actions {
        // Arrange
        let (_shell, mut window) = open_shell().expect("the shell can be set up");
        window.simulate_keystrokes("ctrl-;");
        let shown_before = shows_tooltip_after_resting_on(&mut window, SEARCH_BOX);

        // Act
        act(&mut window);

        // Assert
        wait(&window, PAUSE * 2);
        let while_resting = window.debug_bounds("tooltip").is_some();
        let inside = parts_with_tooltip(&mut window);
        point_away(&mut window);
        assert!(shown_before, "{case}: the tooltip showed before");
        assert!(window.debug_bounds(OPTION_LIST).is_none(), "{case}: the list is closed");
        assert_eq!((while_resting, inside), (false, Vec::new()), "{case}: the pointer has not left the box");
        assert!(shows_tooltip_after_resting_on(&mut window, SEARCH_BOX), "{case}: the pointer came back and rested");
    }
}

/// Covers SESEARCH-010: typing and closing the option list keep no tooltip away when the pointer comes to the box only afterwards.
#[test]
fn tooltip_when_the_box_was_used_with_the_pointer_elsewhere_should_show_once_the_pointer_rests_on_it() {
    for keystrokes in ["c", "alt-down escape"] {
        // Arrange
        let (_shell, mut window) = open_shell().expect("the shell can be set up");
        point_away(&mut window);
        window.simulate_keystrokes("ctrl-;");

        // Act
        window.simulate_keystrokes(keystrokes);

        // Assert
        assert!(shows_tooltip_after_resting_on(&mut window, SEARCH_BOX), "{keystrokes}");
    }
}
