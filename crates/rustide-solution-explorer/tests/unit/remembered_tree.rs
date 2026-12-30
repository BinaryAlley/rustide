//! Unit tests for [`RememberedTree`].

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_user_interface::RememberedPlace as _;
use rustide_workspace::{NodeKey, fixtures::SampleSolutionLoad};
use serde_json::{Value, json};

use crate::remembered_tree::{MOST_SELECTED, RememberedTree};

/// The folder of the solution.
const FOLDER: &str = if cfg!(windows) { r"C:\solutions" } else { "/solutions" };

/// Returns the path of the solution file in `folder`.
fn solution_in(folder: &str) -> PathBuf {
    Path::new(folder).join("SampleSolution.slnx")
}

/// Returns the key of `rest`, which begins with `/` or is empty, below the project `name` of the solution in `folder`.
fn project_key(folder: &str, name: &str, rest: &str) -> NodeKey {
    let project = Path::new(folder).join(name).join(format!("{name}.csproj"));
    NodeKey::from(format!("project|{}{rest}", project.to_string_lossy()).as_str())
}

/// Returns the key of the solution folder `docs` of the solution in `folder`.
fn docs_key(folder: &str) -> NodeKey {
    NodeKey::from(format!("{}/|folder|docs", solution_in(folder).to_string_lossy()).as_str())
}

/// Returns the place where the nodes with `keys` are expanded, of a solution of which nothing is known.
fn expanded(keys: impl IntoIterator<Item = NodeKey>) -> RememberedTree {
    RememberedTree { expanded: Arc::new(keys.into_iter().collect()), ..RememberedTree::default() }
}

/// Covers SOLSTATE-040: what is written is read again, also after the folder with the solution was moved.
#[test]
fn from_value_when_the_solution_was_moved_should_find_the_nodes_in_the_new_folder() {
    // Arrange
    let elsewhere = NodeKey::from("project|/elsewhere/Tools/Tools.csproj");
    let place = |folder: &str| {
        let keys = [docs_key(folder), project_key(folder, "Sample.App", "/Models"), elsewhere.clone()];
        RememberedTree { selected: vec![keys[2].clone(), keys[0].clone()], top: Some(keys[1].clone()), ..expanded(keys) }
    };
    let moved = if cfg!(windows) { "D:/moved/here" } else { "/moved/here" };

    for folder in [FOLDER, moved] {
        // Act
        let written = place(FOLDER).to_value(&solution_in(FOLDER)).expect("something is expanded");
        let read = RememberedTree::from_value(&written, &solution_in(folder));

        // Assert
        let RememberedTree { expanded, selected, top, .. } = place(folder);
        assert_eq!((read.expanded, read.selected, read.top), (expanded, selected, top), "folder: {folder}, written: {written}");
    }
}

/// Covers SOLSTATE-004: for a tree as it is at first nothing is written.
#[test]
fn to_value_when_nothing_is_expanded_or_selected_should_return_none() {
    // Act
    let written = RememberedTree::default().to_value(&solution_in(FOLDER));

    // Assert
    assert_eq!(written, None);
}

/// Covers SOLSTATE-040: nodes that are gone are left out, but not those of a project whose contents are not known now.
#[test]
fn to_value_when_nodes_are_gone_should_leave_out_those_alone() {
    // Arrange
    let load = SampleSolutionLoad::new();
    let tree = Arc::new(load.tree_with_files("Sample.Library", &["Helpers/Helper.cs"]));
    // The sample writes the path of its solution with slashes, and those of its projects as the system does.
    let solution = Path::new(if cfg!(windows) { "C:/solutions/SampleSolution.slnx" } else { "/solutions/SampleSolution.slnx" });
    let docs = NodeKey::from(format!("{}/|folder|docs", solution.to_string_lossy()).as_str());
    let present = [docs, project_key(FOLDER, "Sample.Library", "/Helpers")];
    let still_loading = project_key(FOLDER, "Sample.App", "/Models/Deep");
    let gone = [project_key(FOLDER, "Sample.Library", "/Gone"), project_key(FOLDER, "Sample.Removed", "/Models"), NodeKey::from("nothing")];
    let all = present.iter().chain([&still_loading]).chain(&gone).cloned().collect::<Vec<_>>();
    let place = RememberedTree { selected: all.clone(), top: Some(gone[0].clone()), tree: Some(tree), ..expanded(all) };

    // Act
    let written = place.to_value(solution).expect("something is expanded");

    // Assert
    let read = RememberedTree::from_value(&written, solution);
    let left = [present[0].clone(), present[1].clone(), still_loading];
    assert_eq!(*read.expanded, HashSet::from(left.clone()));
    assert_eq!((read.selected, read.top), (left.to_vec(), None));
}

/// Covers SOLSTATE-046: the limits hold when something is written, and the same nodes are always written in the same way.
#[test]
fn to_value_when_too_much_is_expanded_should_write_the_shortest_keys_up_to_the_limits() {
    let long = "x".repeat(100_000);
    for (case, keys, most) in [
        ("many", (0..60_000).map(|index| format!("{index:06}")).collect::<Vec<_>>(), 50_000),
        ("long", (0..200).map(|index| format!("{long}{index:03}")).collect(), 90),
    ] {
        // Arrange
        let place = || expanded(keys.iter().map(|key| NodeKey::from(key.as_str())).chain([NodeKey::from("a")]));

        // Act
        let written = place().to_value(&solution_in(FOLDER)).expect("something is expanded");

        // Assert
        let listed = written.get("expanded").and_then(Value::as_array).cloned().unwrap_or_default();
        assert!(listed.len() > most / 2 && listed.len() <= most, "case: {case}: {}", listed.len());
        assert_eq!(listed.first(), Some(&json!("ka")), "case: {case}");
        assert!(written.to_string().len() < 9 * 1_048_576, "case: {case}");
        assert_eq!(place().to_value(&solution_in(FOLDER)), Some(written), "case: {case}");
    }
}

/// Covers SOLSTATE-046 for what somebody has written into the file: what makes no sense is left out, and the limits hold.
#[test]
fn from_value_when_it_makes_no_sense_should_leave_that_out() {
    // Arrange
    let many: Vec<String> = (0..60_000).map(|index| format!("k{index}")).collect();
    let nonsense = [json!(null), json!(3), json!([]), json!({ "expanded": "kA", "selected": { "a": 1 }, "top": [] })];
    let mixed = json!({ "expanded": [1, null, "", "k", "x|a", "Ã©", ["kB"], "kA"], "selected": [false, "kB"], "top": "kA" });

    // Act
    let of_nonsense = nonsense.map(|value| RememberedTree::from_value(&value, &solution_in(FOLDER)));
    let of_mixed = RememberedTree::from_value(&mixed, &solution_in(FOLDER));
    let of_many = RememberedTree::from_value(&json!({ "expanded": &many, "selected": &many }), &solution_in(FOLDER));

    // Assert
    for read in of_nonsense {
        assert!(read.expanded.is_empty() && read.selected.is_empty() && read.top.is_none(), "{read:?}");
    }
    assert_eq!(*of_mixed.expanded, HashSet::from([NodeKey::from("A")]));
    assert_eq!((of_mixed.selected, of_mixed.top), (vec![NodeKey::from("B")], Some(NodeKey::from("A"))));
    assert_eq!((of_many.expanded.len(), of_many.selected.len()), (50_000, MOST_SELECTED));
}
