//! Unit tests for finding the nodes of files and folders by their names and paths.

use std::path::PathBuf;

use rustide_platform::is_same_path;
use rustide_workspace::{NodeId, SolutionNode, SolutionTree, fixtures::SampleSolutionLoad};

use super::{file_in, file_of_a_project, folders_below, names_in, path_at_or_above};

/// The files of the project `Sample.Library` in these tests.
const FILES: [&str; 3] = ["Program.cs", "Models/Customer.cs", "Models/Old/Order.cs"];

/// Returns the node of `tree` whose text is `text`.
fn node(tree: &SolutionTree, text: &str) -> NodeId {
    let mut pending = vec![tree.root()];
    while let Some(node_id) = pending.pop() {
        let is_found = tree.node(node_id).is_some_and(|node| node.text() == text);
        if is_found {
            return node_id;
        }
        pending.extend_from_slice(tree.node(node_id).map_or_default(SolutionNode::children));
    }
    tree.root()
}

#[test]
fn folders_below_when_the_folders_are_there_should_return_them_whatever_their_letter_case() {
    // Arrange
    let tree = SampleSolutionLoad::new().tree_with_files("Sample.Library", &FILES);
    let project = node(&tree, "Sample.Library");
    let names = |folders: &[&str]| folders.iter().map(|&name| name.to_owned()).collect::<Vec<_>>();

    // Act
    let found = folders_below(&tree, project, &names(&["models", "Old"]));
    let none = folders_below(&tree, project, &[]);
    let missing = folders_below(&tree, project, &names(&["Models", "New"]));
    let no_folder = folders_below(&tree, project, &names(&["Program.cs"]));

    // Assert
    assert_eq!(found, Some(vec![node(&tree, "Models"), node(&tree, "Old")]));
    assert_eq!(none, Some(Vec::new()));
    assert_eq!((missing, no_folder), (None, None));
}

#[test]
fn file_in_when_the_file_is_directly_there_should_return_it() {
    // Arrange
    let solution = SampleSolutionLoad::new();
    let tree = solution.tree_with_files("Sample.Library", &FILES);
    let path = solution.project_file("Sample.Library", "Models/Customer.cs");

    // Act
    let in_its_folder = file_in(&tree, node(&tree, "Models"), &path);
    let in_another_one = file_in(&tree, node(&tree, "Sample.Library"), &path);

    // Assert
    assert_eq!(in_its_folder, Some(node(&tree, "Customer.cs")));
    assert_eq!(in_another_one, None);
}

#[test]
fn names_in_when_a_folder_has_files_and_folders_should_return_both_in_lower_case() {
    // Arrange
    let tree = SampleSolutionLoad::new().tree_with_files("Sample.Library", &FILES);

    // Act
    let names = names_in(&tree, node(&tree, "Models"));

    // Assert
    assert!(["old", "customer.cs"].iter().all(|name| names.iter().any(|found| found == name)), "{names:?}");
    assert!(!names.iter().any(|name| name == "order.cs"), "{names:?}");
}

#[test]
fn file_of_a_project_when_the_tree_has_the_file_should_find_it() {
    // Arrange
    let solution = SampleSolutionLoad::new();
    let tree = solution.tree_with_files("Sample.Library", &FILES);

    // Act
    let found = FILES.map(|file| file_of_a_project(&tree, &solution.project_file("Sample.Library", file)));
    let unknown = file_of_a_project(&tree, &solution.project_file("Sample.Library", "Models/Other.cs"));

    // Assert
    assert_eq!(found, ["Program.cs", "Customer.cs", "Order.cs"].map(|name| Some(node(&tree, name))));
    assert_eq!(unknown, None);
}

/// Covers one document for each file: the active document may have its path in another spelling than the project has it.
#[test]
fn file_of_a_project_when_the_path_is_spelled_another_way_should_find_it_as_the_disk_would() {
    // Arrange
    let solution = SampleSolutionLoad::new();
    let tree = solution.tree_with_files("Sample.Library", &FILES);
    let path = solution.project_file("Sample.Library", "Models/Customer.cs");
    let spelled = PathBuf::from(path.to_string_lossy().to_uppercase());

    // Act
    let found = file_of_a_project(&tree, &spelled);

    // Assert
    assert_eq!(found, is_same_path(&path, &spelled).then(|| node(&tree, "Customer.cs")));
}

/// Covers FILEOP-217: a node without a path on the disk belongs to the next one above it that has one.
#[test]
fn path_at_or_above_when_the_node_has_no_path_should_return_that_of_the_next_one_above() {
    // Arrange
    let solution = SampleSolutionLoad::new();
    let tree = solution.tree_with_files("Sample.Library", &FILES);

    // Act
    let of_file = path_at_or_above(&tree, node(&tree, "Customer.cs"));
    let of_dependencies = path_at_or_above(&tree, node(&tree, "Dependencies"));

    // Assert
    let is_at = |found: Option<PathBuf>, expected: PathBuf| found.is_some_and(|path| is_same_path(&path, &expected));
    assert!(is_at(of_file, solution.project_file("Sample.Library", "Models/Customer.cs")));
    assert!(of_dependencies.is_some_and(|path| path.extension().is_some_and(|extension| extension == "csproj")));
}
