//! Integration tests for the keys of the Solution Explorer's tree (specs/solution-explorer/tree.md, SETREE-033 and SETREE-035 to SETREE-037).

use std::{collections::BTreeSet, time::Duration};

use gpui::{KeyDownEvent, Keystroke, Modifiers, VisualTestContext, point, px, size};
use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::search_shell::{Focus, SOLUTION_ROW, SearchShell, bounds_of, row_selector, wait};

/// The command of numpad `*` (SETREE-036).
const EXPAND_ALL_DESCENDANTS: &str = "solution-explorer.expand-all-descendants";

/// The command that expands a node.
const EXPAND_NODE: &str = "solution-explorer.expand-node";

/// The command that selects a node.
const SELECT_NODE: &str = "solution-explorer.select-node";

/// Longer than the pause after which a letter begins a new word (SETREE-037).
const LONG_PAUSE: Duration = Duration::from_millis(700);

/// Shorter than the pause after which a letter begins a new word (SETREE-037).
const SHORT_PAUSE: Duration = Duration::from_millis(500);

/// Presses the key that a platform calls `key` and that types `typed`, as the numeric pad's keys do.
fn press(window: &mut VisualTestContext, key: &str, typed: &str) {
    let keystroke = Keystroke { modifiers: Modifiers::none(), key: key.to_owned(), key_char: Some(typed.to_owned()) };
    window.simulate_event(KeyDownEvent { keystroke, is_held: false, prefer_character_input: false });
    window.run_until_parked();
}

/// Returns whether the state says that nodes are being expanded.
fn is_expanding(shell: &SearchShell) -> Option<bool> {
    shell.state().get("isExpandingDescendants").and_then(Value::as_bool)
}

/// Returns the shell with the library holding 100 files and expanded, in a window that shows a part of the rows, with the solution selected.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_many_rows() -> Result<(SearchShell, VisualTestContext), String> {
    let mut shell = SearchShell::with_solution()?;
    let names: Vec<String> = (0..100).map(|index| format!("Invoice{index:03}.cs")).collect();
    shell.load.evaluate_project_with("Sample.Library", &names.iter().map(String::as_str).collect::<Vec<_>>());
    let window = shell.open_window();
    window.simulate_resize(size(px(900.0), px(500.0)));
    shell.run_on(EXPAND_NODE, "Sample.Library");
    shell.run_on(SELECT_NODE, SOLUTION_ROW);
    window.run_until_parked();
    Ok((shell, window))
}

/// Returns the index of the selected row, or one that no row has when none is selected.
fn selected_row(shell: &SearchShell) -> usize {
    let row = shell.state().get("selectedRow").and_then(Value::as_u64);
    row.and_then(|index| usize::try_from(index).ok()).unwrap_or(usize::MAX)
}

/// Covers SETREE-035: Home and End select the first and the last row and scroll there.
#[test]
fn home_and_end_when_the_tree_is_focused_should_select_the_first_and_the_last_row_and_scroll_there() {
    // Arrange
    let (shell, mut window) = shell_with_many_rows().expect("the shell can be set up");
    let last = shell.rows().len() - 1;

    // Act
    window.simulate_keystrokes("end");
    window.run_until_parked();
    let at_the_end = (selected_row(&shell), window.debug_bounds(row_selector(last)).is_some(), window.debug_bounds(row_selector(0)).is_some());
    window.simulate_keystrokes("home");
    window.run_until_parked();
    let at_the_top = (selected_row(&shell), window.debug_bounds(row_selector(last)).is_some(), window.debug_bounds(row_selector(0)).is_some());

    // Assert
    assert_eq!(at_the_end, (last, true, false));
    assert_eq!(at_the_top, (0, false, true));
    assert_eq!(shell.focus(&mut window), Focus::Tree);
}

/// Covers SETREE-035: a page is what makes the row selected before the first of those in view and the new one the last.
#[test]
fn page_keys_when_the_tree_is_focused_should_keep_the_row_selected_before_in_view() {
    // Arrange
    let (shell, mut window) = shell_with_many_rows().expect("the shell can be set up");
    let last = shell.rows().len() - 1;
    let top = bounds_of(&mut window, row_selector(0)).top();

    // Act
    window.simulate_keystrokes("pagedown");
    window.run_until_parked();
    let page = selected_row(&shell);
    let first_top = bounds_of(&mut window, row_selector(0)).top();
    window.simulate_keystrokes("pagedown");
    window.run_until_parked();
    let second = selected_row(&shell);
    let before = bounds_of(&mut window, row_selector(page));
    let is_new_row_drawn = window.debug_bounds(row_selector(second)).is_some();
    window.simulate_keystrokes("end pageup");
    window.run_until_parked();
    let up = selected_row(&shell);
    window.simulate_keystrokes("pageup pageup pageup pageup pageup pageup pageup pageup pageup pageup pageup");
    window.run_until_parked();
    let at_the_top = selected_row(&shell);
    window.simulate_keystrokes(&["pagedown"; 12].join(" "));

    // Assert
    assert!(page > 5, "a page is more than a few rows: {page}");
    assert_eq!(first_top, top, "the first page did not scroll");
    assert_eq!(second, 2 * page);
    assert!(is_new_row_drawn, "the new row is in view");
    assert!(before.top() >= top && before.top() < top + before.size.height, "the row selected before is the first whole one: {before:?} from {top:?}");
    assert_eq!(up, last - page, "a page up is as long as one down");
    assert_eq!((at_the_top, selected_row(&shell)), (0, last), "they stop at the ends");
}

/// Covers SETREE-035 and SESEARCH-026: from a node inside a collapsed one the keys go on from that one, and in the searched tree they do the same.
#[test]
fn page_keys_when_the_selected_node_is_hidden_or_the_tree_is_searched_should_start_at_a_visible_row() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run_on(EXPAND_NODE, "docs");
    shell.run_on(SELECT_NODE, "readme.md");
    shell.run_on("solution-explorer.collapse-node", "docs");

    // Act
    window.simulate_keystrokes("pageup");
    let from_a_hidden_node = shell.selected();
    shell.search_for("order");
    window.simulate_keystrokes("end");
    let last = shell.selected();
    window.simulate_keystrokes("pageup");

    // Assert
    assert_eq!(from_a_hidden_node.as_deref(), Some(SOLUTION_ROW));
    assert_eq!(last.as_deref(), Some("OrderServiceTests.cs"));
    assert_eq!(shell.selected().as_deref(), Some(SOLUTION_ROW));
}

/// Covers SETREE-036: `+` and `-` expand and collapse the selected node, whichever name the platform gives the keys, and do nothing where nothing can be done.
#[test]
fn plus_and_minus_when_a_node_is_selected_should_expand_and_collapse_it() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    let names = [("the character", "+", "-"), ("the key", "add", "subtract")];

    for (case, plus, minus) in names {
        shell.run_on(SELECT_NODE, "docs");

        // Act
        press(&mut window, plus, "+");
        let expanded = shell.expansion("docs");
        press(&mut window, plus, "+");
        let still_expanded = shell.expansion("docs");
        press(&mut window, minus, "-");
        let collapsed = shell.expansion("docs");
        shell.run_on(SELECT_NODE, SOLUTION_ROW);
        let (rows, status) = (shell.rows(), shell.status());
        press(&mut window, minus, "-");
        press(&mut window, plus, "+");

        // Assert
        let seen = [expanded, still_expanded, collapsed];
        assert_eq!(seen.each_ref().map(Option::as_deref), [Some("expanded"), Some("expanded"), Some("collapsed")], "case: {case}");
        assert_eq!((shell.rows(), shell.status()), (rows, status), "the solution stays as it is; case: {case}");
    }
}

/// Covers SETREE-036: `*` expands the selected node and everything below it, and nothing else; on the solution it expands everything.
#[test]
fn asterisk_when_a_node_is_selected_should_expand_everything_below_it() {
    for key in ["*", "multiply"] {
        // Arrange
        let mut shell = SearchShell::with_solution().expect("the shell can be set up");
        let mut window = shell.open_window();
        shell.run_on(SELECT_NODE, "Sample.Library");

        // Act
        press(&mut window, key, "*");
        let rows = shell.rows();
        let selected = shell.selected();
        shell.run_on(SELECT_NODE, SOLUTION_ROW);
        press(&mut window, key, "*");

        // Assert
        let expected = [
            SOLUTION_ROW,
            "  docs",
            "  Sample.App",
            "  Sample.Library",
            "    Dependencies",
            "      Frameworks",
            "        Microsoft.NETCore.App",
            "    Helpers",
            "      MyCustomerHelper.cs",
            "    Services",
            "      OrderService.cs",
            "    customer.json",
            "    CUSTOMERUPPER.txt",
            "  Sample.Library.Tests",
        ];
        assert_eq!(rows, expected, "key: {key}");
        assert_eq!(selected.as_deref(), Some("Sample.Library"), "key: {key}");
        let states: Vec<Option<String>> = shell.rows().iter().map(|row| shell.expansion(row.trim())).collect();
        assert!(states.iter().all(|state| state.as_deref() != Some("collapsed")), "key: {key}, rows: {:?}", shell.rows());
        assert!(shell.rows().len() > 40, "everything is shown: {:?}", shell.rows());
    }
}

/// Covers SETREE-036 and AGENTS.md rules 22 and 24: the command returns at once, the state says that nodes are being expanded, and what the user expands and
/// selects meanwhile stays.
#[test]
fn expand_all_descendants_when_run_should_work_in_the_background_and_keep_what_is_done_meanwhile() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let library = shell.key("Sample.Library");
    let docs = shell.key("docs");
    let before = shell.rows();

    // Act
    let outcome = shell.start(EXPAND_ALL_DESCENDANTS, &[("node", &library)]);
    let meanwhile = (shell.rows(), is_expanding(&shell));
    shell.start(EXPAND_NODE, &[("node", &docs)]);
    shell.start(SELECT_NODE, &[("node", &docs)]);
    shell.context.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(meanwhile, (before, Some(true)), "nothing waits for it");
    assert_eq!(is_expanding(&shell), Some(false));
    assert_eq!(["docs", "Services", "Frameworks"].map(|text| shell.expansion(text)), ["expanded"; 3].map(|state| Some(state.to_owned())));
    assert_eq!(shell.expansion("Sample.App").as_deref(), Some("collapsed"));
    assert_eq!(shell.selected().as_deref(), Some("docs"));
}

/// Covers SETREE-036: collapsing anything gives up what is not complete yet.
#[test]
fn expand_all_descendants_when_something_is_collapsed_meanwhile_should_be_given_up() {
    let commands = ["solution-explorer.collapse-node", "solution-explorer.collapse-all", "solution-explorer.collapse-all-descendants"];
    for command in commands {
        // Arrange
        let shell = SearchShell::with_solution().expect("the shell can be set up");
        shell.run_on(SELECT_NODE, "Sample.Library");
        let library = shell.key("Sample.Library");
        let before = shell.rows();

        // Act
        let node = [("node", library.as_str())];
        shell.start(EXPAND_ALL_DESCENDANTS, &[]);
        let outcome = shell.start(command, if command == "solution-explorer.collapse-node" { &node } else { &[] });
        shell.context.run_until_parked();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "command: {command}");
        assert_eq!((shell.rows(), is_expanding(&shell)), (before, Some(false)), "command: {command}");
    }
}

/// Covers SETREE-036: when the solution changes before the nodes are expanded, those of the new tree are, and when it changes afterwards, new ones are
/// collapsed; when the tree that is shown gives way to another one, nothing happens to that.
#[test]
fn expand_all_descendants_when_the_tree_changes_meanwhile_should_expand_what_is_there_then() {
    let mut new_folder_states = BTreeSet::new();
    for seed in 0..40 {
        // Arrange
        let mut shell = SearchShell::with_seed(seed).expect("the shell can be set up");
        shell.open_solution();
        shell.load.finish_everything();
        shell.context.run_until_parked();
        let library = shell.key("Sample.Library");

        // Act
        shell.start(EXPAND_ALL_DESCENDANTS, &[("node", &library)]);
        shell.load.evaluate_project_with("Sample.Library", &["Queries/Deep/Order.cs", "Services/OrderService.cs"]);
        shell.context.run_until_parked();
        let changed = ["Queries", "Deep", "Services"].map(|text| shell.expansion(text));
        shell.start(EXPAND_ALL_DESCENDANTS, &[("node", &library)]);
        shell.start("solution-explorer.search-for", &[("text", "order")]);
        shell.context.run_until_parked();

        // Assert
        let [queries, deep, services] = changed;
        assert_eq!(services.as_deref(), Some("expanded"), "seed: {seed}");
        assert_eq!(queries.as_deref() == Some("expanded"), deep.as_deref() == Some("expanded"), "all below the node or none; seed: {seed}");
        new_folder_states.insert(queries);
        assert_eq!(is_expanding(&shell), Some(false), "seed: {seed}");
        assert!(shell.rows().iter().any(|row| row.contains("[Order]Service.cs")), "seed: {seed}, rows: {:?}", shell.rows());
    }
    let both = ["collapsed", "expanded"].map(|state| Some(state.to_owned()));
    assert_eq!(new_folder_states, BTreeSet::from(both), "the solution changed before in some cases and afterwards in others");
}

/// Covers SETREE-036 and SETREE-011: a node without children, an unknown one and none at all are refused with a reason, and so is collapsing the solution.
#[test]
fn expand_all_descendants_and_collapse_node_when_there_is_nothing_to_do_should_say_why() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on(EXPAND_NODE, "docs");
    let empty = SearchShell::new().expect("the shell can be set up");
    let rows = shell.rows();

    // Act
    let outcomes = [
        shell.run(EXPAND_ALL_DESCENDANTS, &[]),
        shell.run_on(EXPAND_ALL_DESCENDANTS, "readme.md"),
        shell.run(EXPAND_ALL_DESCENDANTS, &[("node", "no-such-node")]),
        empty.run(EXPAND_ALL_DESCENDANTS, &[]),
        shell.run_on("solution-explorer.collapse-node", SOLUTION_ROW),
    ];

    // Assert
    for (index, outcome) in outcomes.iter().enumerate() {
        assert!(matches!(outcome, CommandOutcome::Failed { message } if !message.is_empty()), "case {index}: {outcome:?}");
    }
    assert_eq!(shell.rows(), rows);
}

/// Covers SETREE-037: a letter selects the next visible row that begins with it, and again after the pause the one after that, on from the top after the last.
#[test]
fn letters_when_typed_with_pauses_should_go_from_match_to_match() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run_on(SELECT_NODE, "docs");
    let rows = shell.rows();
    let steps = [
        ("s", "Sample.App"),
        ("s", "Sample.Library"),
        ("shift-s", "Sample.Library.Tests"),
        ("s", SOLUTION_ROW),
        ("d", "docs"),
        ("d", "docs"),
        ("r", "docs"),
        ("7", "docs"),
        ("ctrl-alt-s", "docs"),
        ("space", "docs"),
    ];

    for (index, (key, expected)) in steps.into_iter().enumerate() {
        // Act
        window.simulate_keystrokes(key);
        wait(&window, LONG_PAUSE);

        // Assert
        assert_eq!(shell.selected().as_deref(), Some(expected), "step {index}: {key}");
    }
    assert_eq!(shell.rows(), rows, "nothing is expanded, so readme.md in docs is no match");
}

/// Covers SETREE-037: letters that follow quickly are one word, up to the pause.
#[test]
fn letters_when_typed_quickly_should_add_up_until_the_pause() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run_on(SELECT_NODE, SOLUTION_ROW);

    // Act
    window.simulate_keystrokes("s a m p l e . L");
    let word = shell.selected();
    wait(&window, SHORT_PAUSE);
    window.simulate_keystrokes("i");
    let still_the_word = shell.selected();
    wait(&window, LONG_PAUSE);
    window.simulate_keystrokes("d");
    let new_word = shell.selected();
    window.simulate_keystrokes("x");
    let without_a_match = shell.selected();
    wait(&window, LONG_PAUSE);
    shell.run_on(EXPAND_NODE, "docs");
    window.simulate_keystrokes("b i g space c");

    // Assert
    let seen = [word, still_the_word, new_word, without_a_match];
    assert_eq!(seen.each_ref().map(Option::as_deref), [Some("Sample.Library"), Some("Sample.Library"), Some("docs"), Some("docs")]);
    assert_eq!(shell.selected().as_deref(), Some("Big Customer Notes.txt"));
}

/// Covers SETREE-036 and SETREE-037: a sign belongs to the word being typed when a row goes on with it, and is the key that collapses otherwise.
#[test]
fn minus_when_a_word_is_being_typed_should_belong_to_it_only_if_a_row_goes_on_with_it() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.load.evaluate_project_with("Sample.Library", &["a (1).cs", "a-b.cs"]);
    shell.context.run_until_parked();
    shell.run_on(EXPAND_NODE, "Sample.Library");
    shell.run_on(SELECT_NODE, "Sample.Library");

    // Act
    window.simulate_keystrokes("a");
    let letter = shell.selected();
    window.simulate_keystrokes("-");
    let sign = shell.selected();
    wait(&window, LONG_PAUSE);
    shell.run_on(SELECT_NODE, "docs");
    window.simulate_keystrokes("s a m p l e . l -");

    // Assert
    assert_eq!((letter.as_deref(), sign.as_deref()), (Some("a (1).cs"), Some("a-b.cs")));
    assert_eq!(shell.selected().as_deref(), Some("Sample.Library"));
    assert_eq!(shell.expansion("Sample.Library").as_deref(), Some("collapsed"), "no row begins with the word and the sign");
}

/// Covers SETREE-037: the row that typing selects scrolls into view.
#[test]
fn letters_when_the_match_is_out_of_view_should_scroll_it_into_view() {
    // Arrange
    let (shell, mut window) = shell_with_many_rows().expect("the shell can be set up");

    // Act
    window.simulate_keystrokes("i n v o i c e 0 9");
    window.run_until_parked();

    // Assert
    assert_eq!(shell.selected().as_deref(), Some("Invoice090.cs"));
    assert!(window.debug_bounds(row_selector(selected_row(&shell))).is_some(), "the row is drawn");
    assert_eq!(shell.row("Invoice090.cs").and_then(|row| row.get("isSelected").cloned()), Some(json!(true)));
}

/// Covers SETREE-033: Down and Up select the row below or above, and stop at the last and the first.
#[test]
fn arrow_keys_when_the_tree_is_focused_should_select_the_next_row_up_to_the_ends() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    let steps = [
        ("down", SOLUTION_ROW),
        ("up", SOLUTION_ROW),
        ("down", "docs"),
        ("down", "Sample.App"),
        ("down", "Sample.Library"),
        ("down", "Sample.Library.Tests"),
        ("down", "Sample.Library.Tests"),
        ("up", "Sample.Library"),
    ];

    for (index, (key, expected)) in steps.into_iter().enumerate() {
        // Act
        window.simulate_keystrokes(key);

        // Assert
        assert_eq!(shell.selected().as_deref(), Some(expected), "step {index}: {key}");
        assert_eq!(shell.focus(&mut window), Focus::Tree, "step {index}: {key}");
    }
}

/// Covers SETREE-033: the selected row is scrolled into view, just as far as needed.
#[test]
fn arrow_keys_when_the_next_row_is_out_of_view_should_scroll_it_into_view() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let names: Vec<String> = (0..100).map(|index| format!("Invoice{index:03}.cs")).collect();
    shell.load.evaluate_project_with("Sample.Library", &names.iter().map(String::as_str).collect::<Vec<_>>());
    let mut window = shell.open_window();
    window.simulate_resize(size(px(900.0), px(500.0)));
    shell.run_on("solution-explorer.expand-node", "Sample.Library");
    shell.run_on("solution-explorer.select-node", SOLUTION_ROW);
    let top = bounds_of(&mut window, row_selector(0)).top();

    // Act
    window.simulate_keystrokes(&["down"; 60].join(" "));
    window.run_until_parked();

    // Assert
    let selected_row = shell.rows().iter().position(|row| Some(row.trim()) == shell.selected().as_deref()).expect("a row is selected");
    let is_next_drawn = window.debug_bounds(row_selector(selected_row + 2)).is_some();
    let is_drawn = window.debug_bounds(row_selector(selected_row)).is_some();
    window.simulate_keystrokes(&["up"; 60].join(" "));
    window.run_until_parked();
    assert_eq!(selected_row, 60);
    assert!(is_drawn, "the selected row is in view");
    assert!(!is_next_drawn, "the tree scrolled no further than it had to");
    assert_eq!(bounds_of(&mut window, row_selector(0)).top(), top, "back at the top");
}

/// Covers SETREE-039 and SETREE-040: the tree has a horizontal scroll bar while a name is too wide for it, and that name a tooltip.
#[test]
fn tree_when_a_name_is_wider_than_it_should_scroll_to_the_side_and_show_the_name_in_a_tooltip() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let long = format!("{}.cs", "AnInvoiceWithAVeryLongName".repeat(12));
    shell.load.evaluate_project_with("Sample.Library", &[&long]);
    let mut window = shell.open_window();
    window.simulate_resize(size(px(900.0), px(500.0)));
    shell.run_on(EXPAND_NODE, "Sample.Library");
    window.run_until_parked();
    let rows = shell.rows();
    let mut has_tooltip = |name: &str| {
        let row = rows.iter().position(|text| text.trim() == name).expect("the node is shown");
        let start = bounds_of(&mut window, row_selector(row));
        window.simulate_mouse_move(point(start.left() + px(100.0), start.center().y), None, Modifiers::none());
        wait(&window, Duration::from_secs(2));
        window.debug_bounds("tooltip").is_some()
    };

    // Act
    let tooltips = [has_tooltip("Sample.App"), has_tooltip(&long)];

    // Assert
    assert_eq!(tooltips, [false, true], "only the long name is cut off");
    assert!(window.debug_bounds("tree-horizontal-scroll-bar").is_some());
}

/// Covers SETREE-033: Enter expands and collapses a node that has children, opens a file, and does nothing to any other node.
#[test]
fn enter_when_the_tree_is_focused_should_do_what_the_selected_node_allows() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run_on("solution-explorer.select-node", "docs");

    // Act
    window.simulate_keystrokes("enter");
    let expanded = shell.expansion("docs");
    window.simulate_keystrokes("enter");
    let collapsed = shell.expansion("docs");
    shell.run_on("solution-explorer.select-node", SOLUTION_ROW);
    let (rows, status) = (shell.rows(), shell.status());
    window.simulate_keystrokes("enter");
    let on_the_solution = (shell.rows(), shell.status());
    shell.run_on("solution-explorer.expand-node", "docs");
    shell.run_on("solution-explorer.select-node", "readme.md");
    window.simulate_keystrokes("enter");
    window.run_until_parked();

    // Assert
    assert_eq!((expanded.as_deref(), collapsed.as_deref()), (Some("expanded"), Some("collapsed")));
    assert_eq!(on_the_solution, (rows, status), "the solution is always expanded");
    assert_eq!(shell.opened(), ["readme.md"]);
    assert_eq!(shell.focus(&mut window), Focus::Document("readme.md".to_owned()));
}

/// Covers SETREE-033 and SESEARCH-026: without a selection and without a solution the keys do no harm.
#[test]
fn keys_when_nothing_is_selected_or_open_should_change_nothing() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let before = shell.state();

    // Act
    window.simulate_keystrokes("down up enter escape home end pageup pagedown + - * a");

    // Assert
    assert_eq!(shell.state(), before);
    assert_eq!(shell.focus(&mut window), Focus::Tree);
}
