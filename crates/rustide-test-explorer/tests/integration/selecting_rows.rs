//! Integration tests for selecting rows of the Test Explorer's list, by command, with the mouse and with the keys (TESTEXP-026, TESTEXP-110 and
//! TESTEXP-112).

use gpui::{Modifiers, MouseButton};
use rustide_commands::CommandOutcome;
use serde_json::json;

use crate::test_explorer_shell::{COLLAPSE, SELECT, TestExplorerShell, click, press, press_on};

/// Returns what the command said when it failed, or an empty text.
fn failure(outcome: &CommandOutcome) -> &str {
    match outcome {
        CommandOutcome::Failed { message } => message,
        CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => "",
    }
}

/// Covers TESTEXP-026 and TESTEXP-112: a row is selected alone, added or taken away, or with all rows from the one selected before, and the states say which
/// rows are selected and how many.
#[test]
fn select_when_given_a_row_should_select_it_alone_toggle_it_or_select_the_range() {
    // Arrange
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");

    // Act
    let alone = (shell.select("Adds_the_price", "only"), shell.selected());
    let added = (shell.select("Counts (2)", "toggle"), shell.selected());
    let range = (shell.select("Starts_at_zero", "range"), shell.selected(), shell.window_state("selectedCount"));
    let taken_away = (shell.select("Counts (2)", "toggle"), shell.selected(), shell.window_state("selectedCount"));
    let without_a_way = (shell.run(SELECT, &[("row", &shell.key_of("CartTests (2)"))]), shell.selected());

    // Assert
    assert_eq!(alone, (CommandOutcome::Completed, vec!["Adds_the_price".to_owned()]));
    assert_eq!(added, (CommandOutcome::Completed, vec!["Adds_the_price".to_owned(), "Counts (2)".to_owned()]));
    let from_counts = ["Counts (2)", "Counts(points: 1)", "Counts(points: 2)", "Starts_at_zero"].map(str::to_owned).to_vec();
    assert_eq!(range, (CommandOutcome::Completed, from_counts.clone(), json!(4)));
    assert_eq!(taken_away, (CommandOutcome::Completed, from_counts.into_iter().skip(1).collect(), json!(3)));
    assert_eq!(without_a_way, (CommandOutcome::Completed, vec!["CartTests (2)".to_owned()]));
}

/// Covers TESTEXP-110: `fullNames` selects every shown test and case that has one of the names, each name in a line of its own.
#[test]
fn select_when_given_full_names_should_select_every_test_and_case_that_has_one_of_them() {
    // Arrange
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");

    // Act
    let cases = (shell.run(SELECT, &[("fullNames", "Shop.Tests.Orders.ScoreTests.Counts")]), shell.selected());
    let names = "Shop.Tests.Orders.CartTests.Adds_the_price\n\n  Shop.Tests.Orders.ScoreTests.Starts_at_zero  \n";
    let two = (shell.run(SELECT, &[("fullNames", names)]), shell.selected());

    // Assert
    assert_eq!(cases, (CommandOutcome::Completed, vec!["Counts(points: 1)".to_owned(), "Counts(points: 2)".to_owned()]));
    assert_eq!(two, (CommandOutcome::Completed, vec!["Adds_the_price".to_owned(), "Starts_at_zero".to_owned()]));
}

/// Covers TESTEXP-110: the order of the names, and a name that is given twice, change nothing: each test that has one of them is selected once, as the
/// list shows them. When several names have no test, the one that was given first is named.
#[test]
fn select_when_full_names_are_given_twice_or_in_another_order_should_select_each_of_their_tests_once() {
    // Arrange
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let (counts, adds) = ("Shop.Tests.Orders.ScoreTests.Counts", "Shop.Tests.Orders.CartTests.Adds_the_price");
    let names = format!("Shop.Tests.Orders.ScoreTests.Starts_at_zero\n{counts}\n{adds}\n{counts}");

    // Act
    let selected = (shell.run(SELECT, &[("fullNames", &names)]), shell.selected(), shell.window_state("selectedCount"));
    let with_two_unknown = shell.run(SELECT, &[("fullNames", &format!("Shop.Second.Unknown\n{adds}\nShop.First.Unknown"))]);

    // Assert
    let expected = ["Adds_the_price", "Counts(points: 1)", "Counts(points: 2)", "Starts_at_zero"].map(str::to_owned).to_vec();
    assert_eq!(selected, (CommandOutcome::Completed, expected.clone(), json!(4)));
    let said = failure(&with_two_unknown);
    assert!(said.contains("Shop.Second.Unknown") && !said.contains("Shop.First.Unknown"), "{with_two_unknown:?}");
    assert_eq!(shell.selected(), expected, "a selection that cannot be made changes nothing");
}

/// Covers TESTEXP-110 and AGENTS.md rule 30: a selection that cannot be made says why and changes nothing.
#[test]
fn select_when_the_row_or_a_name_is_not_shown_should_fail_and_keep_the_selection() {
    // Arrange
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    shell.select("Adds_the_price", "only");
    shell.run_on(COLLAPSE, "ScoreTests (3)");
    let cases = [
        ("no row and no name", vec![], "row"),
        ("a key that is no number", vec![("row", "first")], "first"),
        ("a key that no row has", vec![("row", "12345")], "12345"),
        ("a way that does not exist", vec![("row", "12345"), ("selection", "all")], "all"),
        ("a name that no test has", vec![("fullNames", "Shop.Tests.Orders.CartTests.Adds_the_price\nShop.Nothing")], "Shop.Nothing"),
        ("a name in a folded group", vec![("fullNames", "Shop.Tests.Orders.ScoreTests.Starts_at_zero")], "Starts_at_zero"),
        ("names that are empty", vec![("fullNames", " \n ")], "fullNames"),
    ];

    for (case, arguments, named) in cases {
        // Act
        let outcome = shell.run(SELECT, &arguments);

        // Assert
        assert!(failure(&outcome).contains(named), "{case}: {outcome:?}");
        assert_eq!(shell.selected(), ["Adds_the_price"], "{case}");
    }
}

/// Covers TESTEXP-026: a click selects a row, Ctrl and a click adds one, and Shift and a click selects all rows between.
#[test]
fn click_when_a_row_is_clicked_should_select_it_as_the_held_keys_say() {
    // Arrange
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    click(&mut window, shell.row_of("Adds_the_price"));
    let clicked = shell.selected();
    press_on(&mut window, shell.row_of("Counts (2)"), MouseButton::Left, Modifiers::control(), 1);
    let with_control = shell.selected();
    press_on(&mut window, shell.row_of("Starts_at_zero"), MouseButton::Left, Modifiers::shift(), 1);
    let with_shift = shell.selected();

    // Assert
    assert_eq!(clicked, ["Adds_the_price"]);
    assert_eq!(with_control, ["Adds_the_price", "Counts (2)"]);
    assert_eq!(with_shift, ["Counts (2)", "Counts(points: 1)", "Counts(points: 2)", "Starts_at_zero"]);
}

/// Covers TESTEXP-026: the arrow keys move the selection as in a tree: down and up by one row, right into an unfolded group, left to the group a row is in.
#[test]
fn key_down_when_an_arrow_key_is_pressed_should_move_the_selection_as_in_a_tree() {
    // Arrange
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let mut window = shell.open_window();
    click(&mut window, shell.row_of("CartTests (2)"));

    // Act
    press(&mut window, "down");
    let down = shell.selected();
    press(&mut window, "down");
    press(&mut window, "up");
    let down_and_up = shell.selected();
    press(&mut window, "left");
    let left = shell.selected();
    press(&mut window, "right");
    let right = shell.selected();
    press(&mut window, "right");
    let right_on_a_test = shell.selected();

    // Assert
    assert_eq!(down, ["Adds_the_price"]);
    assert_eq!(down_and_up, ["Adds_the_price"]);
    assert_eq!(left, ["CartTests (2)"]);
    assert_eq!(right, ["Adds_the_price"]);
    assert_eq!(right_on_a_test, ["Adds_the_price"]);
}
