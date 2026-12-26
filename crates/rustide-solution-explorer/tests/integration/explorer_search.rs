//! Integration tests for the search of [`rustide_solution_explorer::SolutionExplorer`], run by command: what the tree shows, what stays, and what changes while
//! a search is shown.

use std::fs;

use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, SelectedItems, SettingsRegistry, SolutionService, StateRegistry};
use rustide_workspace::fixtures::SampleSolutionLoad;
use serde_json::{Value, json};

use crate::search_shell::{
    CLEAR_SEARCH, CLOSE_SEARCH_OPTIONS, FOCUS_SEARCH, PAUSE, SEARCH_EXTERNAL_ITEMS, SEARCH_FILE_CONTENTS, SEARCH_FOR, SEARCH_OPTIONS, SOLUTION_ROW,
    SearchShell, outline, rows_of, selected_text,
};

/// The rows of a search for `customer` in the sample solution.
const CUSTOMER_ROWS: [&str; 14] = [
    SOLUTION_ROW,
    "  docs",
    "    Big [Customer] Notes.txt",
    "  Sample.App",
    "    wwwroot",
    "      [customer].css",
    "    Models",
    "      [Customer].cs",
    "      [Customer]Order.cs",
    "  Sample.Library",
    "    Helpers",
    "      My[Customer]Helper.cs",
    "    [customer].json",
    "    [CUSTOMER]UPPER.txt",
];

/// The rows of the sample solution before anything is expanded.
const COLLAPSED_ROWS: [&str; 5] = [SOLUTION_ROW, "  docs", "  Sample.App", "  Sample.Library", "  Sample.Library.Tests"];

/// Returns the value of `field` in the search's part of `state`.
fn search_field<'state>(state: &'state Value, field: &str) -> Option<&'state Value> {
    state.get("search")?.get(field)
}

/// Covers SESEARCH-040, SESEARCH-041, SESEARCH-043, SESEARCH-080, SESEARCH-081 and SESEARCH-082.
#[test]
fn search_for_when_names_match_should_show_the_matches_below_their_parents_with_their_highlights() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let before = shell.state();

    // Act
    let outcome = shell.search_for("customer");

    // Assert
    let state = shell.state();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(outline(&before), COLLAPSED_ROWS);
    assert_eq!(outline(&state), CUSTOMER_ROWS);
    assert_eq!(search_field(&before, "text"), Some(&json!("")), "state: {before}");
    assert_eq!(search_field(&before, "resultsFor"), Some(&Value::Null), "state: {before}");
    assert_eq!(search_field(&before, "status"), Some(&json!("idle")), "state: {before}");
    assert_eq!(search_field(&state, "text"), Some(&json!("customer")), "the box shows the text, as if it had been typed");
    assert_eq!(search_field(&state, "resultsFor"), Some(&json!("customer")), "state: {state}");
    assert_eq!(search_field(&state, "status"), Some(&json!("finished")), "state: {state}");
    assert_eq!(search_field(&state, "matchCount"), Some(&json!(7)), "state: {state}");
    assert_eq!(search_field(&state, "message"), Some(&Value::Null), "state: {state}");
    for parent in ["docs", "Sample.App", "wwwroot", "Models", "Sample.Library", "Helpers"] {
        assert_eq!(shell.expansion(parent).as_deref(), Some("expanded"), "{parent} leads to a match");
    }
}

/// Covers SESEARCH-044 and SESEARCH-082: a row found by its words says that it matches, though nothing in it is highlighted.
#[test]
fn search_for_when_a_name_is_found_by_its_words_should_mark_it_as_a_match_without_a_highlight() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");

    // Act
    shell.search_for("order customer");

    // Assert
    assert_eq!(shell.rows(), [SOLUTION_ROW, "  Sample.App", "    Models", "      CustomerOrder.cs (match)"]);
    assert_eq!(shell.row("Models").and_then(|row| row.get("isMatch").cloned()), Some(json!(false)), "a parent is not a match");
    assert_eq!(shell.row("CustomerOrder.cs").and_then(|row| row.get("highlights").cloned()), Some(json!([])));
}

/// Covers SESEARCH-080 and SESEARCH-030: searching by command waits for nothing, however short the text.
#[test]
fn search_for_when_the_text_is_short_should_search_at_once() {
    for text in ["c", "cus", "cust", "custo"] {
        // Arrange
        let shell = SearchShell::with_solution().expect("the shell can be set up");

        // Act
        let outcome = shell.start(SEARCH_FOR, &[("text", text)]);

        // Assert
        let started = shell.state();
        shell.context.run_until_parked();
        let finished = shell.state();
        assert_eq!(outcome, CommandOutcome::Completed, "{text}");
        assert_eq!(search_field(&started, "status"), Some(&json!("running")), "{text}: {started}");
        assert_eq!(search_field(&finished, "status"), Some(&json!("finished")), "{text}: {finished}");
        assert_eq!(search_field(&finished, "resultsFor"), Some(&json!(text)), "{text}: {finished}");
    }
}

/// Covers SESEARCH-065, SESEARCH-067 and SESEARCH-080: the command returns at once, the rows on screen stay until there are matches, and then change in one
/// step, never to an empty tree.
#[test]
fn search_for_when_the_search_runs_should_return_first_and_replace_the_rows_in_one_step() {
    for seed in 0..8 {
        // Arrange
        let mut shell = SearchShell::with_seed(seed).expect("the shell can be set up");
        shell.open_solution();
        shell.load.finish_everything();
        shell.context.run_until_parked();

        for (text, finished_count) in [("customer", CUSTOMER_ROWS.len()), ("order", 9)] {
            let rows_before = shell.rows();

            // Act
            let outcome = shell.start(SEARCH_FOR, &[("text", text)]);

            // Assert
            let started = shell.state();
            let mut steps = Vec::new();
            shell.at_each_step(|state| steps.push(outline(state)));
            let finished = shell.rows();
            assert_eq!(outcome, CommandOutcome::Completed, "{text}");
            assert_eq!(search_field(&started, "status"), Some(&json!("running")), "{text}: it has not finished: {started}");
            assert_eq!(search_field(&started, "text"), Some(&json!(text)), "{text}: {started}");
            assert_eq!(outline(&started), rows_before, "{text}");
            assert_eq!(finished.len(), finished_count, "{text}: {finished:?}");
            let replaced = steps.iter().position(|rows| *rows != rows_before).unwrap_or(steps.len());
            let are_results = |rows: &Vec<String>| !rows.is_empty() && rows.iter().all(|row| finished.contains(row));
            assert!(steps.iter().skip(replaced).all(are_results), "seed {seed}, {text}: {steps:?}");
        }
    }
}

/// Covers SESEARCH-067 and SESEARCH-069: matches found later are added at their places, whatever their number.
#[test]
fn search_for_when_very_many_names_match_should_only_add_rows_until_all_are_shown() {
    // Arrange
    const FILE_COUNT: usize = 1_000;
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let names: Vec<String> = (0..FILE_COUNT).map(|index| format!("Folder{:02}/Invoice{index:04}.cs", index % 50)).collect();
    shell.load.evaluate_project_with("Sample.Library", &names.iter().map(String::as_str).collect::<Vec<_>>());
    shell.context.run_until_parked();
    let mut match_counts = Vec::new();

    // Act
    shell.start(SEARCH_FOR, &[("text", "invoice")]);

    // Assert
    shell.at_each_step(|state| {
        if search_field(state, "resultsFor") == Some(&json!("invoice")) {
            match_counts.push(search_field(state, "matchCount").and_then(Value::as_u64).unwrap_or_default());
        }
    });
    assert!(match_counts.is_sorted(), "nothing found is taken away: {match_counts:?}");
    assert_eq!(match_counts.last(), Some(&1_000));
    let rows = shell.rows();
    assert_eq!(rows.len(), FILE_COUNT + 50 + 2, "the files, their folders, the project and the solution");
    assert_eq!(rows.get(..4), Some([SOLUTION_ROW, "  Sample.Library", "    Folder00", "      [Invoice]0000.cs"].map(str::to_owned).as_slice()));
}

/// Covers SESEARCH-066: the results of a search that another one or clearing stopped are never shown, whenever that happened.
#[test]
fn search_for_when_another_search_or_clearing_stops_it_should_never_show_its_results() {
    let cases = [("another search", SEARCH_FOR, vec![("text", "order")], json!("order")), ("clearing", CLEAR_SEARCH, vec![], Value::Null)];

    for (case, stopping, arguments, expected) in cases {
        for steps_before in 0..6 {
            // Arrange
            let shell = SearchShell::with_solution().expect("the shell can be set up");
            shell.start(SEARCH_FOR, &[("text", "customer")]);
            for _ in 0..steps_before {
                shell.context.executor().tick();
            }
            let was_shown = search_field(&shell.state(), "resultsFor") == Some(&json!("customer"));

            // Act
            let outcome = shell.start(stopping, &arguments);

            // Assert
            assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
            let can_stay = was_shown && stopping == SEARCH_FOR;
            shell.at_each_step(|state| {
                let is_stale = search_field(state, "resultsFor") == Some(&json!("customer"));
                assert!(!is_stale || can_stay, "case: {case} after {steps_before} steps: {state}");
            });
            assert_eq!(shell.search().get("resultsFor"), Some(&expected), "case: {case} after {steps_before} steps");
        }
    }
}

/// Covers SESEARCH-031, SESEARCH-060 and SESEARCH-080: clearing by command and searching for nothing both bring the full tree back.
#[test]
fn clear_search_when_results_are_shown_should_bring_back_the_full_tree_with_its_expanded_nodes() {
    let cases = [("the clear command", CLEAR_SEARCH, vec![]), ("empty text", SEARCH_FOR, vec![("text", "")])];

    for (case, command, arguments) in cases {
        // Arrange
        let shell = SearchShell::with_solution().expect("the shell can be set up");
        shell.run_on("solution-explorer.expand-node", "docs");
        shell.run_on("solution-explorer.expand-node", "Sample.App");
        let before = shell.rows();
        shell.search_for("big customer");
        let results = shell.rows();

        // Act
        let outcome = shell.run(command, &arguments);

        // Assert
        let search = shell.search();
        assert_eq!(results, [SOLUTION_ROW, "  docs", "    [Big Customer] Notes.txt"], "case: {case}");
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!(shell.rows(), before, "case: {case}");
        assert_eq!(search.get("text"), Some(&json!("")), "case: {case}: the box is empty: {search}");
        assert_eq!(search.get("resultsFor"), Some(&Value::Null), "case: {case}: {search}");
        assert_eq!(search.get("status"), Some(&json!("idle")), "case: {case}: {search}");
    }
}

/// Covers SESEARCH-060 and SESEARCH-080.
#[test]
fn clear_search_when_nothing_was_searched_should_change_nothing() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on("solution-explorer.select-node", "Sample.App");
    let before = shell.state();

    // Act
    let outcome = shell.run(CLEAR_SEARCH, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.state(), before);
}

/// Covers SESEARCH-045 and SESEARCH-082.
#[test]
fn search_for_when_nothing_matches_should_show_the_message_in_an_empty_tree() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");

    // Act
    shell.search_for("invoice");

    // Assert
    let state = shell.state();
    assert_eq!(rows_of(&state), Vec::<Value>::new(), "not even the solution is shown");
    assert_eq!(search_field(&state, "message"), Some(&json!("No matching items")), "state: {state}");
    assert_eq!(search_field(&state, "matchCount"), Some(&json!(0)), "state: {state}");
    assert_eq!(search_field(&state, "status"), Some(&json!("finished")), "state: {state}");
    assert_eq!(state.get("selectedNode"), Some(&Value::Null), "state: {state}");
}

/// Covers SESEARCH-046: the first match is selected, without opening it and without a place in the navigation history.
#[test]
fn search_for_when_the_search_finishes_should_select_the_first_match_and_open_nothing() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on("solution-explorer.select-node", "Sample.Library");

    // Act
    shell.search_for("customer");

    // Assert
    assert_eq!(shell.selected().as_deref(), Some("Big Customer Notes.txt"), "a match, not the solution or a folder above it");
    assert_eq!(shell.opened(), Vec::<String>::new());
    let history = shell.context.read(|app| StateRegistry::read(app, "shell.navigation-history")).unwrap_or_default();
    assert_eq!(history.get("rows"), Some(&json!([])), "history: {history}");
}

/// Covers SESEARCH-041: a folder that matches shows none of its children, so it has no chevron and cannot be expanded.
#[test]
fn search_for_when_only_a_folder_matches_should_show_it_as_a_row_that_cannot_be_expanded() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");

    // Act
    shell.search_for("models");

    // Assert
    assert_eq!(shell.rows(), [SOLUTION_ROW, "  Sample.App", "    [Models]"]);
    assert_eq!(shell.expansion("Models").as_deref(), Some("none"));
    let expanded = shell.run_on("solution-explorer.expand-node", "Models");
    assert!(matches!(expanded, CommandOutcome::Failed { .. }), "{expanded:?}");
    assert_eq!(shell.rows().len(), 3, "its files are not shown");
}

/// Covers SESEARCH-051: nodes are collapsed and expanded in the results alone, and each new search starts expanded.
#[test]
fn collapse_node_when_results_are_shown_should_change_neither_the_matches_nor_the_full_tree() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on("solution-explorer.expand-node", "Sample.App");
    let full_tree = shell.rows();
    shell.search_for("customer");

    // Act
    let collapsed = shell.run_on("solution-explorer.collapse-node", "Models");

    // Assert
    let while_collapsed = (shell.rows(), shell.expansion("Models"));
    let expanded = shell.run_on("solution-explorer.expand-node", "Models");
    let expanded_again = shell.rows();
    shell.run_on("solution-explorer.collapse-node", "Sample.App");
    shell.search_for("customer.cs");
    let next_search = shell.rows();
    shell.run_on("solution-explorer.select-node", "Sample.App");
    shell.run(CLEAR_SEARCH, &[]);
    assert_eq!((collapsed, expanded), (CommandOutcome::Completed, CommandOutcome::Completed));
    let without_models: Vec<&str> = CUSTOMER_ROWS.into_iter().filter(|row| !matches!(*row, "      [Customer].cs" | "      [Customer]Order.cs")).collect();
    assert_eq!(while_collapsed.0, without_models);
    assert_eq!(while_collapsed.1.as_deref(), Some("collapsed"));
    assert_eq!(expanded_again, CUSTOMER_ROWS);
    assert_eq!(next_search, [SOLUTION_ROW, "  Sample.App", "    wwwroot", "      [customer.cs]s", "    Models", "      [Customer.cs]"], "fully expanded");
    assert_eq!(shell.rows(), full_tree, "Sample.App is still expanded, and Models still collapsed, in the full tree");
}

/// Covers SESEARCH-051: Collapse All and Collapse All Descendants work on the rows of the results.
#[test]
fn collapse_all_when_results_are_shown_should_collapse_the_results_only() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on("solution-explorer.expand-node", "docs");
    shell.run_on("solution-explorer.expand-node", "Sample.Library");
    let full_tree = shell.rows();
    shell.search_for("customer");
    shell.run_on("solution-explorer.select-node", "Sample.App");

    // Act
    let descendants = shell.run("solution-explorer.collapse-all-descendants", &[]);
    let after_descendants = shell.rows();
    shell.run_on("solution-explorer.expand-node", "Sample.App");
    let inside = shell.rows();
    let all = shell.run("solution-explorer.collapse-all", &[]);

    // Assert
    assert_eq!((descendants, all), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(after_descendants.get(3..5), Some(["  Sample.App".to_owned(), "  Sample.Library".to_owned()].as_slice()), "{after_descendants:?}");
    assert_eq!(inside.get(3..6), Some(["  Sample.App".to_owned(), "    wwwroot".to_owned(), "    Models".to_owned()].as_slice()), "{inside:?}");
    assert_eq!(shell.rows(), [SOLUTION_ROW, "  docs", "  Sample.App", "  Sample.Library"], "the solution and its direct children that lead to a match");
    shell.run(CLEAR_SEARCH, &[]);
    assert_eq!(shell.rows(), full_tree, "nothing changed in the full tree");
}

/// Covers SESEARCH-061: the selected item stays selected, its parents are expanded to show it, and it is itself expanded only if it was before.
#[test]
fn clear_search_when_an_item_is_selected_should_show_it_selected_in_the_full_tree() {
    let without_file = ["    Dependencies", "    Helpers", "    Services", "    customer.json", "    CUSTOMERUPPER.txt"];
    let with_file = ["    Dependencies", "    Helpers", "      MyCustomerHelper.cs", "    Services", "    customer.json", "    CUSTOMERUPPER.txt"];
    let cases = [
        ("a file", "MyCustomerHelper.cs", false, with_file.to_vec()),
        ("a folder that was collapsed", "Helpers", false, without_file.to_vec()),
        ("a folder that was expanded", "Helpers", true, with_file.to_vec()),
    ];

    for (case, selected, is_expanded_before, inside_library) in cases {
        // Arrange
        let shell = SearchShell::with_solution().expect("the shell can be set up");
        if is_expanded_before {
            shell.run_on("solution-explorer.expand-node", "Sample.Library");
            shell.run_on("solution-explorer.expand-node", "Helpers");
            shell.run_on("solution-explorer.collapse-node", "Sample.Library");
        }
        shell.search_for("helper");
        shell.run_on("solution-explorer.select-node", selected);

        // Act
        shell.run(CLEAR_SEARCH, &[]);

        // Assert
        let expected = [COLLAPSED_ROWS.get(..4).unwrap_or_default(), inside_library.as_slice(), COLLAPSED_ROWS.get(4..).unwrap_or_default()].concat();
        assert_eq!(shell.rows(), expected, "case: {case}: only what it takes to show the item was expanded");
        assert_eq!(shell.selected().as_deref(), Some(selected), "case: {case}");
    }
}

/// Covers SESEARCH-061: after a search without results the item selected before is selected again.
#[test]
fn clear_search_when_nothing_matched_should_select_the_item_selected_before_again() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on("solution-explorer.expand-node", "docs");
    shell.run_on("solution-explorer.select-node", "readme.md");
    let before = shell.rows();
    shell.search_for("invoice");
    let results = shell.rows();

    // Act
    shell.run(CLEAR_SEARCH, &[]);

    // Assert
    assert_eq!(results, Vec::<String>::new());
    assert_eq!(shell.selected().as_deref(), Some("readme.md"));
    assert_eq!(shell.rows(), before);
}

/// Covers SESEARCH-050: opening a file keeps the search with its text, results and selection.
#[test]
fn open_when_results_are_shown_should_open_the_file_and_keep_the_search() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("customer");
    shell.run_on("solution-explorer.select-node", "Customer.cs");
    let before = shell.state();

    // Act
    let outcome = shell.run("solution-explorer.open", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.opened(), ["Customer.cs"]);
    assert_eq!(shell.state(), before);
    assert_eq!(outline(&before), CUSTOMER_ROWS);
}

/// Covers SESEARCH-082: a command that names an item which is not among the rows shown says so and changes nothing.
#[test]
fn select_node_when_the_item_is_not_among_the_results_should_fail_and_change_nothing() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on("solution-explorer.expand-node", "docs");
    let (readme, tests) = (shell.key("readme.md"), shell.key("Sample.Library.Tests"));
    shell.search_for("customer");
    let before = shell.state();
    let cases = [
        ("selecting a file", "solution-explorer.select-node", &readme),
        ("opening a file", "solution-explorer.open", &readme),
        ("expanding a project", "solution-explorer.expand-node", &tests),
        ("collapsing a project", "solution-explorer.collapse-node", &tests),
    ];

    for (case, command, key) in cases {
        // Act
        let outcome = shell.run(command, &[("node", key)]);

        // Assert
        assert_ne!(key, "", "case: {case}: the full tree has it");
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {case}: {outcome:?}");
        assert_eq!(shell.state(), before, "case: {case}");
        assert_eq!(shell.opened(), Vec::<String>::new(), "case: {case}");
    }
}

/// Covers SESEARCH-052: saving a project in the results also saves its files that do not match.
#[test]
fn saves_file_when_a_project_is_selected_in_the_results_should_cover_its_files_that_do_not_match() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("customer");
    let results = shell.rows();
    shell.run_on("solution-explorer.select-node", "Sample.Library");
    let saving = shell.saving().expect("the Solution Explorer says what saving its selection saves");
    let cases = [("Sample.Library", "Services/OrderService.cs", true), ("Sample.Library", "customer.json", true), ("Sample.App", "Models/Customer.cs", false)];

    for (project, file, expected) in cases {
        // Act
        let is_saved = shell.context.read(|app| (saving.saves_file)(&shell.load.project_file(project, file), app));

        // Assert
        assert_eq!(is_saved, expected, "{file} of {project}");
    }
    let selected = shell.context.read(|app| (saving.selected_items)(app));
    assert_eq!(selected, SelectedItems::One { name: "Sample.Library.csproj".into() });
    assert_eq!(results, CUSTOMER_ROWS, "OrderService.cs is not among the results");
}

/// Covers SESEARCH-054 and the edge case of closing the tool window during a search.
#[test]
fn view_solution_explorer_when_it_was_closed_during_a_search_should_show_the_search_again() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("customer");
    let before = shell.state();
    let closed = shell.run("window.close-tool-window", &[("toolWindow", "solution-explorer")]);
    let while_closed = shell.state();

    // Act
    let shown = shell.run("view.solution-explorer", &[]);

    // Assert
    assert_eq!((closed, shown), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(outline(&before), CUSTOMER_ROWS);
    assert_eq!(while_closed, before);
    assert_eq!(shell.state(), before);
}

/// Covers SESEARCH-056: the results follow the solution, and the text, the selection and the collapsed nodes stay.
#[test]
fn search_when_files_are_added_and_removed_should_follow_the_solution_and_keep_what_the_user_chose() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("customer");
    shell.run_on("solution-explorer.collapse-node", "Models");
    shell.run_on("solution-explorer.select-node", "customer.json");
    let before = shell.rows();

    // Act
    shell.load.evaluate_project_with("Sample.Library", &["Helpers/MyCustomerHelper.cs", "customer.json", "Reports/Customers.md", "Reports/Totals.md"]);
    let mut steps = Vec::new();
    shell.at_each_step(|state| steps.push((outline(state), selected_text(state))));

    // Assert
    let state = shell.state();
    let after = outline(&state);
    let library = ["  Sample.Library", "    Helpers", "      My[Customer]Helper.cs", "    Reports", "      [Customer]s.md", "    [customer].json"];
    assert_eq!(after.get(7..), Some(library.map(str::to_owned).as_slice()), "CUSTOMERUPPER.txt is gone and Customers.md is there: {after:?}");
    assert_eq!(after.get(..7), before.get(..7), "the other projects show what they showed");
    assert_eq!(shell.expansion("Models").as_deref(), Some("collapsed"));
    assert_eq!(shell.selected().as_deref(), Some("customer.json"));
    assert_eq!(search_field(&state, "text"), Some(&json!("customer")), "state: {state}");
    assert_eq!(search_field(&state, "matchCount"), Some(&json!(7)), "state: {state}");
    for (rows, selected) in steps {
        assert!(rows == before || rows == after, "the rows change in one step: {rows:?}");
        assert_eq!(selected.as_deref(), Some("customer.json"));
    }
}

/// Covers SESEARCH-056 and the edge case of an item that is deleted while it is selected in the results.
#[test]
fn search_when_the_selected_item_is_removed_should_drop_it_and_keep_the_search() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("customer");
    let removed = shell.key("customer.json");
    shell.run_on("solution-explorer.select-node", "customer.json");

    // Act
    shell.load.evaluate_project_with("Sample.Library", &["Helpers/MyCustomerHelper.cs"]);
    shell.context.run_until_parked();

    // Assert
    let state = shell.state();
    assert_ne!(removed, "");
    assert_ne!(state.get("selectedNode"), Some(&json!(removed)), "state: {state}");
    assert_eq!(outline(&state), CUSTOMER_ROWS.get(..12).unwrap_or_default());
    assert_eq!(search_field(&state, "resultsFor"), Some(&json!("customer")), "state: {state}");
}

/// Covers OUTSIDE-062 and OUTSIDE-064: in the full tree and in the results the next item is selected instead of one that is gone, and nothing is opened.
#[test]
fn evaluated_project_when_the_selected_file_is_gone_should_select_the_next_item_without_opening_it() {
    for searched in ["", "customer"] {
        // Arrange
        let shell = SearchShell::with_solution().expect("the shell can be set up");
        if searched.is_empty() {
            shell.run_on("solution-explorer.expand-node", "Sample.Library");
        } else {
            shell.search_for(searched);
        }
        shell.run_on("solution-explorer.select-node", "customer.json");
        let selected_before = shell.selected();
        let opened_before = shell.opened();

        // Act
        shell.load.evaluate_project_with("Sample.Library", &["Helpers/MyCustomerHelper.cs", "CUSTOMERUPPER.txt"]);
        shell.context.run_until_parked();

        // Assert
        assert_eq!(selected_before.as_deref(), Some("customer.json"), "searched: {searched}");
        assert_eq!(shell.selected().as_deref(), Some("CUSTOMERUPPER.txt"), "searched: {searched}");
        assert_eq!(shell.opened(), opened_before, "searched: {searched}");
    }
}

/// Covers OUTSIDE-062: nobody knows what is in a project that cannot be read, so its selected file is selected again once it can.
#[test]
fn evaluated_project_when_it_could_not_be_read_for_a_while_should_select_the_same_file_again() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on("solution-explorer.expand-node", "Sample.Library");
    shell.run_on("solution-explorer.select-node", "customer.json");
    shell.load.fail_project("Sample.Library");
    shell.context.run_until_parked();
    let while_failed = shell.selected();

    // Act
    shell.load.evaluate_project("Sample.Library");
    shell.context.run_until_parked();

    // Assert
    assert_eq!(while_failed, None);
    assert_eq!(shell.selected().as_deref(), Some("customer.json"));
}

/// Covers SESEARCH-057: a search covers what is loaded, and each project's matches appear when it has loaded.
#[test]
fn search_when_projects_load_later_should_add_the_matches_of_each_project() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    shell.open_solution();
    shell.load.read_solution();
    shell.context.run_until_parked();
    shell.search_for("customer");
    let nothing_loaded = shell.rows();

    // Act
    shell.load.evaluate_project("Sample.Library");
    shell.context.run_until_parked();
    shell.run_on("solution-explorer.select-node", "customer.json");
    let library_loaded = shell.rows();
    shell.load.evaluate_project("Sample.App");
    shell.load.evaluate_project("Sample.Library.Tests");
    shell.load.finish();
    shell.context.run_until_parked();

    // Assert
    assert_eq!(nothing_loaded, CUSTOMER_ROWS.get(..3).unwrap_or_default(), "the files of solution folders are known from the start");
    assert_eq!(library_loaded, [CUSTOMER_ROWS.get(..3).unwrap_or_default(), CUSTOMER_ROWS.get(9..).unwrap_or_default()].concat());
    assert_eq!(shell.rows(), CUSTOMER_ROWS);
    assert_eq!(shell.selected().as_deref(), Some("customer.json"), "SESEARCH-046: what the user selected stays selected");
}

/// Covers SESEARCH-057 and SESEARCH-045: the message shows only once no project is loading any more.
#[test]
fn search_when_nothing_matches_yet_should_show_the_message_only_after_every_project_has_loaded() {
    // Arrange
    let mut shell = SearchShell::new().expect("the shell can be set up");
    shell.open_solution();
    shell.load.read_solution();
    shell.context.run_until_parked();

    // Act
    shell.search_for("invoice");

    // Assert
    let [first, second, last] = SampleSolutionLoad::PROJECTS;
    let mut messages = vec![shell.search().get("message").cloned()];
    for project in [first, second] {
        shell.load.evaluate_project(project);
        shell.context.run_until_parked();
        messages.push(shell.search().get("message").cloned());
    }
    shell.load.evaluate_project(last);
    shell.load.finish();
    shell.context.run_until_parked();
    assert_eq!(messages, vec![Some(Value::Null); 3], "a project is still loading");
    assert_eq!(shell.search().get("message"), Some(&json!("No matching items")));
    assert_eq!(shell.rows(), Vec::<String>::new());
}

/// Covers SESEARCH-057 and SETREE-042: a project that failed to load is found by its row's text, once, and its files are not known.
#[test]
fn search_when_a_project_failed_to_load_should_find_it_by_its_rows_text() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.load.fail_project("Sample.Library.Tests");
    shell.context.run_until_parked();

    // Act
    shell.search_for("unloaded");

    // Assert
    assert_eq!(shell.rows(), ["Solution 'SampleSolution' (2 of 3 projects)", "  Sample.Library.Tests ([unloaded])"]);
    shell.search_for("orderservicetests");
    assert_eq!(shell.rows(), Vec::<String>::new(), "its file is not known any more");
}

/// Covers SESEARCH-058: closing the solution and opening another one both clear the search.
#[test]
fn close_when_a_search_is_shown_should_clear_the_search() {
    for opens_another in [false, true] {
        // Arrange
        let mut shell = SearchShell::with_solution().expect("the shell can be set up");
        shell.search_for("customer");
        let solution = shell.solution.clone();

        // Act
        if opens_another {
            shell.load = SampleSolutionLoad::new();
            shell.open_solution();
            shell.load.finish_everything();
        } else {
            solution.update(&mut shell.context, SolutionService::close);
        }
        shell.context.run_until_parked();

        // Assert
        let state = shell.state();
        let expected = if opens_another { COLLAPSED_ROWS.to_vec() } else { Vec::new() };
        assert_eq!(search_field(&state, "text"), Some(&json!("")), "opens another: {opens_another}: {state}");
        assert_eq!(search_field(&state, "resultsFor"), Some(&Value::Null), "opens another: {opens_another}: {state}");
        assert_eq!(outline(&state), expected, "opens another: {opens_another}");
    }
}

/// Covers SESEARCH-058 and SESEARCH-066: a search that runs when the solution is closed shows nothing afterwards.
#[test]
fn close_when_a_search_is_running_should_never_show_its_results() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let outcome = shell.start(SEARCH_FOR, &[("text", "customer")]);
    let solution = shell.solution.clone();

    // Act
    solution.update(&mut shell.context, SolutionService::close);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    shell.at_each_step(|state| assert_eq!(rows_of(state), Vec::<Value>::new(), "state: {state}"));
    assert_eq!(shell.search().get("resultsFor"), Some(&Value::Null));
}

/// Covers SESEARCH-058: without a solution the text is taken and nothing is searched.
#[test]
fn search_for_when_no_solution_is_open_should_keep_the_text_and_search_nothing() {
    // Arrange
    let shell = SearchShell::new().expect("the shell can be set up");

    // Act
    shell.search_for("customer");

    // Assert
    let state = shell.state();
    assert_eq!(search_field(&state, "text"), Some(&json!("customer")), "state: {state}");
    assert_eq!(search_field(&state, "resultsFor"), Some(&Value::Null), "state: {state}");
    assert_eq!(search_field(&state, "message"), Some(&Value::Null), "nothing was searched, so nothing is missing: {state}");
    assert_eq!(rows_of(&state), Vec::<Value>::new());
}

/// Covers SESEARCH-072, SESEARCH-080, SESEARCH-081 and NOTDONE-006.
#[test]
fn search_within_file_contents_when_chosen_should_say_that_it_is_not_implemented_and_search_nothing_again() {
    // Arrange
    let label = "Search within file contents";
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("customer");
    shell.run_on("solution-explorer.collapse-node", "Models");
    let before = shell.state();

    // Act
    let outcome = shell.run(SEARCH_FILE_CONTENTS, &[]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::NotImplemented { message } if message.contains(label)), "{outcome:?}");
    assert!(shell.status().contains(label), "the status bar says so: {}", shell.status());
    shell.context.executor().advance_clock(PAUSE * 2);
    shell.context.run_until_parked();
    assert_eq!(shell.state(), before, "it stays off, and no new search expanded the collapsed node");
    assert_eq!(shell.expansion("Models").as_deref(), Some("collapsed"));
}

/// Covers SESEARCH-013, SESEARCH-071 and SESEARCH-080: the option is turned on and off, and each time the shown search runs again at once, with the same text
/// and, in a solution without external files, the same results. Nothing is reported.
#[test]
fn search_within_external_items_when_chosen_should_change_and_run_the_shown_search_again() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("customer");
    let status = shell.status();

    for is_on in [true, false, true] {
        shell.run_on("solution-explorer.collapse-node", "Models");
        let rows = shell.rows();

        // Act
        let outcome = shell.start(SEARCH_EXTERNAL_ITEMS, &[]);

        // Assert
        let started = shell.state();
        shell.context.run_until_parked();
        let finished = shell.state();
        assert_eq!(outcome, CommandOutcome::Completed, "on: {is_on}");
        assert_eq!(started.pointer("/search/options/1/isOn"), Some(&json!(is_on)), "on: {is_on}: {started}");
        assert_eq!(started.pointer("/search/options/0/isOn"), Some(&json!(false)), "on: {is_on}: {started}");
        assert_eq!(search_field(&started, "status"), Some(&json!("running")), "on: {is_on}: {started}");
        assert_eq!((outline(&started), rows.len()), (rows, CUSTOMER_ROWS.len() - 2), "on: {is_on}: SESEARCH-067: the rows stay until there are new ones");
        assert_eq!(outline(&finished), CUSTOMER_ROWS, "on: {is_on}: it ran again, so everything is expanded");
        assert_eq!(search_field(&finished, "text"), Some(&json!("customer")), "on: {is_on}: {finished}");
        assert_eq!(search_field(&finished, "status"), Some(&json!("finished")), "on: {is_on}: {finished}");
        assert_eq!(finished.pointer("/search/options/1/isOn"), Some(&json!(is_on)), "on: {is_on}: {finished}");
        assert_eq!(shell.status(), status, "on: {is_on}");
    }
}

/// Covers SESEARCH-013 and SESEARCH-071: without a search shown there is nothing to run again.
#[test]
fn search_within_external_items_when_nothing_is_searched_should_only_change() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let rows = shell.rows();

    // Act
    let outcome = shell.start(SEARCH_EXTERNAL_ITEMS, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    shell.at_each_step(|state| {
        assert_eq!(search_field(state, "status"), Some(&json!("idle")), "state: {state}");
        assert_eq!(search_field(state, "resultsFor"), Some(&Value::Null), "state: {state}");
        assert_eq!(state.pointer("/search/options/1/isOn"), Some(&json!(true)), "state: {state}");
    });
    assert_eq!(shell.rows(), rows);
}

/// Covers SESEARCH-017 and ADR 0004: the option is kept after a restart, for the whole IDE, and its value is in the settings file under its command's id.
#[test]
fn search_within_external_items_when_rustide_starts_again_should_be_as_it_was_left() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let start = || {
        let shell = SearchShell::with_solution().expect("the shell can be set up");
        shell.context.update(|app| SettingsRegistry::start(app, Some(folder.path().to_path_buf())));
        shell.context.run_until_parked();
        shell
    };
    let saved = || fs::read(folder.path().join("settings.json")).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    let is_on = |shell: &SearchShell| shell.state().pointer("/search/options/1/isOn").cloned();
    let mut seen = Vec::new();

    for _ in 0..3 {
        // Act
        let shell = start();

        // Assert
        seen.push((is_on(&shell), saved()));
        shell.run(SEARCH_EXTERNAL_ITEMS, &[]);
        shell.context.executor().set_block_on_ticks(10_000..=10_000);
        shell.context.quit();
    }
    let file = |value: bool| Some(json!({ SEARCH_EXTERNAL_ITEMS: value }));
    assert_eq!(seen, [(Some(json!(false)), None), (Some(json!(true)), file(true)), (Some(json!(false)), file(false))]);
}

/// Covers SESEARCH-012, SESEARCH-017, SESEARCH-071, SESEARCH-072, SESEARCH-081 and NOTDONE-006: the options as automation reads them.
#[test]
fn state_when_the_search_is_at_rest_should_list_both_options_off_and_one_not_implemented() {
    // Arrange
    let shell = SearchShell::new().expect("the shell can be set up");

    // Act
    let search = shell.search();

    // Assert
    assert_eq!(
        search.get("options"),
        Some(&json!([
            { "command": SEARCH_FILE_CONTENTS, "label": "Search within file contents", "isOn": false, "isImplemented": false },
            { "command": SEARCH_EXTERNAL_ITEMS, "label": "Search within external items", "isOn": false, "isImplemented": true },
        ])),
        "search: {search}"
    );
    assert_eq!(search.get("isOptionListOpen"), Some(&json!(false)), "search: {search}");
    assert_eq!(search.get("highlightedOption"), Some(&Value::Null), "search: {search}");
}

/// Covers SESEARCH-080 and SESEARCH-081.
#[test]
fn search_options_when_run_should_open_the_option_list_and_close_it_again() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("customer");
    let cases = [
        ("opening", SEARCH_OPTIONS, true),
        ("closing with the same command", SEARCH_OPTIONS, false),
        ("closing a closed list", CLOSE_SEARCH_OPTIONS, false),
        ("opening again", SEARCH_OPTIONS, true),
        ("closing", CLOSE_SEARCH_OPTIONS, false),
    ];

    for (case, command, is_open) in cases {
        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        let search = shell.search();
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!(search.get("isOptionListOpen"), Some(&json!(is_open)), "case: {case}: {search}");
        assert_eq!(search.get("highlightedOption"), Some(&Value::Null), "case: {case}: {search}");
        assert_eq!(search.get("text"), Some(&json!("customer")), "case: {case}: {search}");
        assert_eq!(shell.rows(), CUSTOMER_ROWS, "case: {case}");
    }
}

/// Covers SESEARCH-071 to SESEARCH-073, SESEARCH-080 and NOTDONE-005: only the search within file contents is marked as not implemented.
#[test]
fn create_when_called_should_register_the_search_commands_and_mark_only_file_contents_as_not_implemented() {
    // Arrange
    let shell = SearchShell::new().expect("the shell can be set up");
    let cases = [
        (FOCUS_SEARCH, true),
        (SEARCH_FOR, true),
        (CLEAR_SEARCH, true),
        (SEARCH_OPTIONS, true),
        (CLOSE_SEARCH_OPTIONS, true),
        (SEARCH_FILE_CONTENTS, false),
        (SEARCH_EXTERNAL_ITEMS, true),
    ];

    for (id, expected) in cases {
        // Act
        let (command, is_implemented) =
            shell.context.read(|app| (CommandDispatcher::command(app, CommandId::new(id)), CommandDispatcher::is_implemented(app, CommandId::new(id))));

        // Assert
        assert!(command.is_some(), "{id} is registered");
        assert_eq!(is_implemented, expected, "{id}");
    }
    let focus = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(FOCUS_SEARCH)));
    assert_eq!(focus.map(|command| (command.shortcut, command.shortcut_context)), Some((Some("Ctrl+;"), None)), "SESEARCH-020: it works everywhere");
}

/// Covers SESEARCH-020 and SESEARCH-080: focusing the box works without a window, and shows the Solution Explorer when it is closed.
#[test]
fn search_when_the_solution_explorer_is_closed_should_show_and_activate_it() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run("window.close-tool-window", &[("toolWindow", "solution-explorer")]);
    let active = || shell.context.read(|app| StateRegistry::read(app, "shell.docking")).and_then(|docking| docking.get("active").cloned());
    let while_closed = active();

    // Act
    let outcome = shell.run(FOCUS_SEARCH, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_ne!(while_closed, Some(json!("solution-explorer")));
    assert_eq!(active(), Some(json!("solution-explorer")));
}

/// Covers SESEARCH-096: a row that is only a parent of matches is selected again too, after Back and after an option was turned on.
#[test]
fn back_when_a_parent_of_matches_was_selected_should_select_it_again() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("customer");
    shell.run_on("solution-explorer.select-node", "Models");

    for (case, commands) in [("Home and Back", ["solution-explorer.home", "solution-explorer.back"]), ("an option", [SEARCH_EXTERNAL_ITEMS; 2])] {
        // Act
        let outcomes = commands.map(|command| shell.run(command, &[]));

        // Assert
        assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed], "case: {case}");
        assert_eq!(shell.rows(), CUSTOMER_ROWS, "case: {case}");
        assert_eq!(shell.selected().as_deref(), Some("Models"), "case: {case}");
    }
}

/// Covers SESEARCH-096: what the user selects in the rows shown while the search runs again counts, not what was selected when it started.
#[test]
fn search_within_external_items_when_another_row_is_selected_meanwhile_should_keep_that_one() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("customer");
    shell.run_on("solution-explorer.select-node", "Models");
    let key = shell.key("customer.json");
    shell.start(SEARCH_EXTERNAL_ITEMS, &[]);

    // Act
    let outcome = shell.start("solution-explorer.select-node", &[("node", &key)]);

    // Assert
    shell.context.run_until_parked();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.selected().as_deref(), Some("customer.json"));
}

/// Covers SESEARCH-046 and SESEARCH-096: while a new search runs, the rows shown are those of the one before it, and what is selected there is not remembered
/// for the new one.
#[test]
fn back_when_the_search_was_left_before_it_showed_anything_should_select_its_first_match() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("customer");
    shell.run_on("solution-explorer.select-node", "CUSTOMERUPPER.txt");
    shell.start(SEARCH_FOR, &[("text", "customerupper")]);
    shell.start(SEARCH_FOR, &[("text", "customer")]);
    shell.run("solution-explorer.home", &[]);

    // Act
    let outcome = shell.run("solution-explorer.back", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.rows(), CUSTOMER_ROWS);
    assert_eq!(shell.selected().as_deref(), Some("Big Customer Notes.txt"));
}

/// Covers SESEARCH-098 and SETOOL-020 with no solution open: Home empties the box, and then has nothing to do.
#[test]
fn home_when_no_solution_is_open_should_empty_the_box() {
    // Arrange
    let shell = SearchShell::new().expect("the shell can be set up");
    shell.search_for("customer");
    let text = || shell.search().get("text").cloned();
    let before = text();

    // Act
    let outcome = shell.run("solution-explorer.home", &[]);

    // Assert
    let after = text();
    let again = shell.run("solution-explorer.home", &[]);
    assert_eq!((before, after), (Some(json!("customer")), Some(json!(""))));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(matches!(again, CommandOutcome::Failed { .. }), "{again:?}");
}

/// Covers SESEARCH-017: an option that is read from the settings file while a search is shown runs it again, as turning it on does.
#[test]
fn start_when_the_option_is_on_in_the_settings_file_should_run_the_shown_search_again() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    fs::write(folder.path().join("settings.json"), json!({ SEARCH_EXTERNAL_ITEMS: true }).to_string()).expect("the file can be written");
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.search_for("customer");
    shell.run_on("solution-explorer.collapse-node", "Models");

    // Act
    shell.context.update(|app| SettingsRegistry::start(app, Some(folder.path().to_path_buf())));

    // Assert
    shell.context.run_until_parked();
    assert_eq!(shell.state().pointer("/search/options/1/isOn"), Some(&json!(true)));
    assert_eq!(shell.rows(), CUSTOMER_ROWS);
}
