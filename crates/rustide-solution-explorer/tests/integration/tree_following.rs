//! Integration tests for how the Solution Explorer's tree follows the changes of the solution (specs/solution-explorer/tree.md, SETREE-044).

use std::collections::BTreeSet;

use gpui::{Modifiers, MouseButton, px, size};
use rustide_commands::CommandOutcome;
use rustide_user_interface::SolutionService;
use rustide_workspace::NodeKey;
use serde_json::{Value, json};

use crate::{
    file_shell::FileShell,
    search_shell::{SOLUTION_ROW, SearchShell, bounds_of, row_selector},
};

/// The command that expands a node with everything below it.
const EXPAND_ALL_DESCENDANTS: &str = "solution-explorer.expand-all-descendants";

/// The command that expands a node.
const EXPAND_NODE: &str = "solution-explorer.expand-node";

/// The command that collapses a node.
const COLLAPSE_NODE: &str = "solution-explorer.collapse-node";

/// The command that selects a node.
const SELECT_NODE: &str = "solution-explorer.select-node";

/// How many folders the class library has: more than have their rows worked out at once.
const FOLDER_COUNT: usize = 600;

/// The folders of the class library that the tests add. They are the first ones, so that their rows are always in the part of the state that is read.
const ADDED_FOLDERS: [&str; 2] = ["Added1", "Added2"];

/// Has the class library hold [`FOLDER_COUNT`] folders with a file in each, and `further` files.
fn change_library(shell: &SearchShell, further: &[&str]) {
    let names: Vec<String> = (0..FOLDER_COUNT).map(|index| format!("Folder{index:03}/Order{index:03}.cs")).collect();
    let files: Vec<&str> = names.iter().map(String::as_str).chain(further.iter().copied()).collect();
    shell.load.evaluate_project_with("Sample.Library", &files);
}

/// Returns the shell with the class library of [`change_library`] and every node expanded. Work that waits at the same time runs in an order that depends on
/// `seed`.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_everything_expanded(seed: u64) -> Result<SearchShell, String> {
    let mut shell = SearchShell::with_seed(seed)?;
    shell.open_solution();
    shell.load.finish_everything();
    change_library(&shell, &[]);
    shell.context.run_until_parked();
    shell.run_on(EXPAND_ALL_DESCENDANTS, SOLUTION_ROW);
    Ok(shell)
}

/// Returns the key of `name`, written with `/`, in the class library, or an empty text while no solution is open.
fn library_key(shell: &SearchShell, name: &str) -> String {
    let Some(tree) = shell.context.read(|app| shell.solution.read(app).tree()) else { return String::new() };
    let root = tree.node(tree.root()).map_or_default(|solution| solution.children().to_vec());
    let library = root.into_iter().filter_map(|child| tree.node(child)).find(|node| node.text() == "Sample.Library");
    library.map_or_default(|node| format!("{}/{name}", node.key().as_str()))
}

/// Returns which of [`ADDED_FOLDERS`] the latest tree of the solution has.
fn added_in_solution(shell: &SearchShell) -> Vec<&'static str> {
    let tree = shell.context.read(|app| shell.solution.read(app).tree());
    let has = |name: &&str| tree.as_ref().is_some_and(|latest| latest.find(&NodeKey::from(library_key(shell, name).as_str())).is_some());
    ADDED_FOLDERS.into_iter().filter(has).collect()
}

/// Returns which of [`ADDED_FOLDERS`] have a row.
fn added_in_rows(state: &Value) -> Vec<&'static str> {
    let rows = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    ADDED_FOLDERS.into_iter().filter(|name| rows.iter().any(|row| row.get("text") == Some(&json!(name)))).collect()
}

/// Returns whether `state` says that the rows of a changed solution are being worked out.
fn is_following(state: &Value) -> Option<bool> {
    state.get("isFollowingSolution").and_then(Value::as_bool)
}

/// Adds the folder `name`, and lets things happen until the solution has it, but no longer.
///
/// # Panics
///
/// Panics when the solution never gets it, which makes the test fail.
fn add_until_in_solution(shell: &SearchShell, name: &str) {
    change_library(shell, &[&format!("{name}/New.cs")]);
    while !added_in_solution(shell).contains(&name) {
        assert!(shell.context.executor().tick(), "the solution never got {name}");
    }
}

/// Covers SETREE-044 and AGENTS.md rules 24 and 25: the rows of a changed solution are worked out in the background and shown all at once, and the state says
/// so until then.
#[test]
fn follow_when_many_nodes_are_expanded_should_show_the_new_rows_once_they_are_complete() {
    // Arrange
    let shell = shell_with_everything_expanded(0).expect("the shell can be set up");
    let mut seen = Vec::new();
    let before = shell.state();
    change_library(&shell, &["Added1/New.cs"]);

    // Act
    shell.at_each_step(|state| {
        seen.push((!added_in_solution(&shell).is_empty(), !added_in_rows(state).is_empty(), is_following(state), state.get("rowCount").cloned()));
    });

    // Assert
    let last = seen.last().cloned().unwrap_or_default();
    assert_eq!(is_following(&before), Some(false), "nothing has changed yet");
    assert!(seen.iter().any(|(is_in_solution, has_row, ..)| *is_in_solution && !has_row), "the window went on before the rows were complete");
    assert!(seen.iter().all(|(is_in_solution, has_row, following, _)| *following == Some(true) || is_in_solution == has_row), "steps: {seen:?}");
    assert_eq!((last.0, last.1, last.2), (true, true, Some(false)));
    let of_the_rows: BTreeSet<(bool, Option<u64>)> = seen.iter().map(|(_, has_row, _, count)| (*has_row, count.as_ref().and_then(Value::as_u64))).collect();
    assert_eq!(of_the_rows.len(), 2, "the rows are those from before or the new ones, never a mix: {of_the_rows:?}");
}

/// Covers SETREE-044: with few nodes expanded, a change shows as soon as the solution has it.
#[test]
fn follow_when_few_nodes_are_expanded_should_show_the_new_rows_at_once() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    shell.run_on(EXPAND_NODE, "Sample.Library");
    shell.load.evaluate_project_with("Sample.Library", &["Added1/New.cs"]);
    let mut seen = Vec::new();

    // Act
    shell.at_each_step(|state| seen.push((added_in_solution(&shell), added_in_rows(state), is_following(state))));

    // Assert
    assert!(seen.iter().all(|(in_solution, in_rows, _)| in_solution == in_rows), "steps: {seen:?}");
    assert!(seen.iter().all(|(.., following)| *following == Some(false)), "no rows are built in the background: {seen:?}");
    assert_eq!(seen.last(), Some(&(vec!["Added1"], vec!["Added1"], Some(false))));
}

/// Covers SETREE-044 and AGENTS.md rule 25: rows that are being worked out are shown although the solution has changed again, those of the change follow, and
/// the two are never mixed.
#[test]
fn follow_when_the_solution_changes_again_meanwhile_should_show_the_first_rows_and_then_the_latest() {
    let mut did_solution_go_ahead = BTreeSet::new();
    for seed in 0..20 {
        // Arrange
        let shell = shell_with_everything_expanded(seed).expect("the shell can be set up");
        add_until_in_solution(&shell, "Added1");
        let mut shown = vec![added_in_rows(&shell.state())];
        let mut was_ahead = false;
        change_library(&shell, &["Added2/New.cs"]);

        // Act
        shell.at_each_step(|state| {
            let now = added_in_rows(state);
            was_ahead |= now.is_empty() && added_in_solution(&shell) == ["Added2"];
            if shown.last() != Some(&now) {
                shown.push(now);
            }
        });

        // Assert
        shown.retain(|rows| !rows.is_empty());
        assert_eq!((shown, is_following(&shell.state())), (vec![vec!["Added1"], vec!["Added2"]], Some(false)), "seed: {seed}");
        did_solution_go_ahead.insert(was_ahead);
    }
    assert!(did_solution_go_ahead.contains(&true), "in some cases the solution changed before the first rows were complete");
}

/// Covers SETREE-044: what is expanded, collapsed and selected while the rows are worked out shows at once and stays.
#[test]
fn follow_when_nodes_are_expanded_and_selected_meanwhile_should_keep_that() {
    // Arrange
    let shell = shell_with_everything_expanded(0).expect("the shell can be set up");
    shell.run_on(COLLAPSE_NODE, "docs");
    let folders = ["Folder000", "Folder001"].map(|name| library_key(&shell, name));
    let file = library_key(&shell, "Folder001/Order001.cs");
    let docs = shell.key("docs");
    add_until_in_solution(&shell, "Added1");
    let expansions = || ["Folder000", "Folder001", "docs"].map(|text| shell.expansion(text));

    // Act
    let mut outcomes = Vec::new();
    for (command, key) in [(COLLAPSE_NODE, &folders[0]), (COLLAPSE_NODE, &folders[1]), (EXPAND_NODE, &docs), (SELECT_NODE, &file)] {
        outcomes.push(shell.start(command, &[("node", key)]));
    }
    let meanwhile = (added_in_rows(&shell.state()), expansions(), shell.selected());
    shell.context.run_until_parked();

    // Assert
    let expected = ["collapsed", "expanded", "expanded"].map(|state| Some(state.to_owned()));
    assert_eq!(outcomes, vec![CommandOutcome::Completed; 4]);
    assert_eq!(meanwhile, (Vec::new(), expected.clone(), Some("Order001.cs".to_owned())), "the rows from before can be used");
    assert_eq!((added_in_rows(&shell.state()), expansions(), shell.selected()), (vec!["Added1"], expected, Some("Order001.cs".to_owned())));
}

/// Covers SETREE-044: when very much is expanded or collapsed at once meanwhile, the new rows have that too.
#[test]
fn follow_when_everything_is_collapsed_or_expanded_meanwhile_should_keep_that() {
    let cases = [
        ("everything collapsed", "solution-explorer.collapse-all", None, "Sample.Library", "collapsed"),
        ("a project with everything below it collapsed", "solution-explorer.collapse-all-descendants", Some("Sample.Library"), "Sample.Library", "collapsed"),
        ("a project with everything below it expanded", EXPAND_ALL_DESCENDANTS, Some("Sample.App"), "Models", "expanded"),
    ];
    for (case, command, node, changed, expected) in cases {
        // Arrange
        let shell = shell_with_everything_expanded(0).expect("the shell can be set up");
        shell.run_on("solution-explorer.collapse-all-descendants", "Sample.App");
        let key = node.map(|text| shell.key(text));
        add_until_in_solution(&shell, "Added1");

        // Act
        let outcome = shell.start(command, &key.iter().map(|key| ("node", key.as_str())).collect::<Vec<_>>());
        shell.context.run_until_parked();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!(shell.expansion(changed).as_deref(), Some(expected), "case: {case}");
        assert_eq!(is_following(&shell.state()), Some(false), "case: {case}");
        shell.run_on(EXPAND_NODE, "Sample.Library");
        let expansions = ["Added1", "Folder300"].map(|text| shell.expansion(text));
        let of_folder = if command == EXPAND_ALL_DESCENDANTS { "expanded" } else { "collapsed" };
        assert_eq!(expansions.each_ref().map(Option::as_deref), [Some("collapsed"), Some(of_folder)], "case: {case}");
    }
}

/// Covers SETREE-044: the tree stays scrolled where it was, and an open context menu stays open.
#[test]
fn follow_when_the_tree_is_scrolled_and_a_menu_is_open_should_keep_both() {
    // Arrange
    let mut shell = shell_with_everything_expanded(0).expect("the shell can be set up");
    let mut window = shell.open_window();
    window.simulate_resize(size(px(900.0), px(500.0)));
    let file = library_key(&shell, "Folder200/Order200.cs");
    shell.run(SELECT_NODE, &[("node", &file)]);
    window.run_until_parked();
    let row = shell.state().get("selectedRow").and_then(Value::as_u64).and_then(|row| usize::try_from(row).ok()).expect("the file has a row");
    let place = bounds_of(&mut window, row_selector(row));
    window.simulate_mouse_down(place.center(), MouseButton::Right, Modifiers::none());
    window.run_until_parked();
    let was_open = shell.state().get("isContextMenuOpen").cloned();
    // It comes after all folders, so no row in view moves.
    change_library(&shell, &["Last.cs"]);

    // Act
    window.run_until_parked();

    // Assert
    let state = shell.state();
    assert!(shell.row("Last.cs").is_some(), "the new rows are shown");
    assert_eq!((was_open, state.get("isContextMenuOpen")), (Some(json!(true)), Some(&json!(true))));
    assert_eq!(state.get("selectedNode"), Some(&json!(file)));
    assert_eq!(bounds_of(&mut window, row_selector(row)).top(), place.top());
}

/// Covers SETREE-044 and SENEST-005: a selected file that comes to nest under another one has a row in the new tree.
#[test]
fn follow_when_the_nesting_is_switched_should_show_the_selected_file() {
    // Arrange
    let shell = shell_with_everything_expanded(0).expect("the shell can be set up");
    change_library(&shell, &["Added1/settings.json", "Added1/settings.Development.json"]);
    shell.context.run_until_parked();
    shell.run(SELECT_NODE, &[("node", &library_key(&shell, "Added1/settings.Development.json"))]);
    let before = shell.rows().len();

    // Act
    let outcome = shell.run("solution-explorer.select-file-nesting-set", &[("set", "web")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.expansion("settings.json").as_deref(), Some("expanded"), "the other file is nested under it");
    assert_eq!((shell.selected().as_deref(), shell.rows().len()), (Some("settings.Development.json"), before));
}

/// Covers SETREE-044 and FILEOP-190: a file that was added is selected once the tree has it.
#[test]
fn follow_when_a_file_was_added_should_select_it() {
    // Arrange
    let files = FileShell::with_further_projects(FOLDER_COUNT).expect("the shell can be set up");
    let solution_row = files.shell.rows().first().cloned().unwrap_or_default();
    files.shell.run_on(EXPAND_ALL_DESCENDANTS, &solution_row);

    // Act
    let outcome = files.add("Sample.Library/Models", "Invoice.cs");

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(files.shell.selected().as_deref(), Some("Invoice.cs"));
}

/// Covers SETREE-044 and SESEARCH-056: the results of a search follow the solution too, and the full tree is up to date when it comes back.
#[test]
fn follow_when_the_results_of_a_search_are_shown_should_bring_them_up_to_date() {
    // Arrange
    let shell = shell_with_everything_expanded(0).expect("the shell can be set up");
    shell.search_for("New.cs");
    let before = shell.rows().len();
    change_library(&shell, &["Added1/New.cs"]);

    // Act
    shell.context.run_until_parked();

    // Assert
    let results = shell.rows();
    let after_search = shell.run("solution-explorer.clear-search", &[]);
    assert_eq!(before, 0, "nothing was called that");
    assert!(results.iter().any(|row| row.contains("[New.cs]")), "results: {results:?}");
    assert_eq!((after_search, added_in_rows(&shell.state())), (CommandOutcome::Completed, vec!["Added1"]));
}

/// Covers SETREE-044: rows that are complete only after the solution was closed are given up.
#[test]
fn follow_when_the_solution_is_closed_meanwhile_should_show_nothing() {
    // Arrange
    let mut shell = shell_with_everything_expanded(0).expect("the shell can be set up");
    add_until_in_solution(&shell, "Added1");

    // Act
    shell.solution.update(&mut shell.context, SolutionService::close);
    let mut row_counts = BTreeSet::new();
    shell.at_each_step(|state| {
        row_counts.insert(state.get("rowCount").and_then(Value::as_u64));
    });

    // Assert
    assert_eq!(row_counts, BTreeSet::from([Some(0)]));
    assert_eq!(is_following(&shell.state()), Some(false));
}
