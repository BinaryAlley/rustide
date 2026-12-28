//! Unit tests for [`SelectionSaving`].

use std::{fs, path::Path, sync::Arc};

use rustide_user_interface::SelectedKind;
use rustide_workspace::{
    NodeId, SolutionFile, SolutionSession, SolutionTree,
    fixtures::{SampleSolutionFolder, SampleSolutionLoad},
};

use crate::selection_saving::SelectionSaving;

/// Returns the tree of a solution in a folder of its own, next to the folder of its project `Shop`, which failed to load
/// when `is_failed`.
fn tree(is_failed: bool) -> Option<Arc<SolutionTree>> {
    let text = r#"<Solution><Folder Name="/docs/"><File Path="readme.md" /></Folder><Project Path="../shop/Shop.csproj" /></Solution>"#;
    let solution = SolutionFile::parse(&Path::new("work").join("solution").join("Shop.slnx"), text).ok()?;
    let mut session = SolutionSession::new(solution);
    if is_failed {
        session.fail_loading_projects("the language host stopped");
    }
    Some(Arc::new(session.build_tree()))
}

/// Returns the node of `tree` whose text starts with `text`, at any depth.
fn node_called(tree: &SolutionTree, text: &str) -> Option<NodeId> {
    let mut pending = vec![tree.root()];
    while let Some(node_id) = pending.pop() {
        let node = tree.node(node_id)?;
        if node.text().starts_with(text) {
            return Some(node_id);
        }
        pending.extend_from_slice(node.children());
    }
    None
}

/// Covers FILECMD-022 and FILECMD-025: each kind of node has the name it is saved by, and only those that stand for a file can
/// be saved. A project that failed to load is named like any other.
#[test]
fn new_when_a_node_is_selected_should_name_it_by_its_file_and_say_whether_it_can_be_saved() {
    // Arrange
    let cases = [
        ("the solution", false, "Solution ", "Shop.slnx", true),
        ("a project", false, "Shop", "Shop.csproj", true),
        ("a project that failed to load", true, "Shop", "Shop.csproj", true),
        ("a solution folder", false, "docs", "docs", false),
        ("a file", false, "readme", "readme.md", true),
    ];

    for (case, is_failed, text, name, is_savable) in cases {
        let tree = tree(is_failed).expect("the solution is valid");
        let node_id = node_called(&tree, text).expect("the solution has the node");

        // Act
        let selection = SelectionSaving::new(tree, node_id).expect("the node is in the tree");

        // Assert
        assert_eq!(selection.name().as_ref(), name, "case: {case}");
        assert_eq!(selection.is_savable(), is_savable, "case: {case}");
    }
}

/// Covers MENUBAR-052: the menus take a project that failed to load for a project, and what is neither a file nor a project for something else.
#[test]
fn selected_kind_when_a_node_is_selected_should_say_what_the_menus_take_it_for() {
    // Arrange
    let cases = [
        (false, "Solution ", SelectedKind::Other),
        (false, "Shop", SelectedKind::Project),
        (true, "Shop", SelectedKind::Project),
        (false, "docs", SelectedKind::Other),
        (false, "readme", SelectedKind::File),
    ];

    for (is_failed, text, expected) in cases {
        let tree = tree(is_failed).expect("the solution is valid");
        let node_id = node_called(&tree, text).expect("the solution has the node");
        let selection = SelectionSaving::new(tree, node_id).expect("the node is in the tree");

        // Act
        let kind = selection.selected_kind();

        // Assert
        assert_eq!(kind, expected, "case: {text}, failed to load: {is_failed}");
    }
}

/// Covers REFS-020: the menus take a reference to a project for one, so that Edit > Remove takes it out.
#[test]
fn selected_kind_when_a_reference_to_a_project_is_selected_should_be_a_reference() {
    // Arrange
    let folder = SampleSolutionFolder::new(0).expect("the solution can be written");
    let project = folder.project_path("Sample.Library");
    let text = r#"<Project><ItemGroup><ProjectReference Include="../Sample.Standard/Sample.Standard.csproj" /></ItemGroup></Project>"#;
    fs::write(&project, text).expect("the project can be written");
    let mut session = SolutionSession::new(SolutionFile::read(&folder.path("SampleSolution.slnx")).expect("the solution is valid"));
    session.apply_project_outcome(&project, folder.evaluation("Sample.Library"));
    let tree = Arc::new(session.build_tree());
    let library = node_called(&tree, "Sample.Library").expect("the solution has the project");
    let mut pending = vec![library];
    let mut kinds = Vec::new();

    // Act
    while let Some(node_id) = pending.pop() {
        let node = tree.node(node_id).expect("the node is in the tree");
        if node.text() == "Sample.Standard" {
            kinds.extend(SelectionSaving::new(Arc::clone(&tree), node_id).map(|selection| selection.selected_kind()));
        }
        pending.extend_from_slice(node.children());
    }

    // Assert
    assert_eq!(kinds, [SelectedKind::Reference]);
}

/// Covers FILECMD-022: a project that failed to load saves its own file only, and a file is found however its path is
/// written.
#[test]
fn saves_file_when_the_solution_writes_a_path_with_parent_segments_should_find_the_file_by_its_plain_path() {
    // Arrange
    let project_file = Path::new("work").join("shop").join("Shop.csproj");
    let other_file = Path::new("work").join("shop").join("Order.cs");

    for is_failed in [false, true] {
        let tree = tree(is_failed).expect("the solution is valid");
        let node_id = node_called(&tree, "Shop").expect("the solution has the project");
        let selection = SelectionSaving::new(tree, node_id).expect("the node is in the tree");

        // Act
        let saves_project_file = selection.saves_file(&project_file);

        // Assert
        assert!(saves_project_file, "failed to load: {is_failed}");
        assert!(selection.saves_file(&Path::new("work").join("solution").join("..").join("shop").join("Shop.csproj")), "failed to load: {is_failed}");
        assert!(!selection.saves_file(&other_file), "failed to load: {is_failed}");
    }
}

/// Covers ERRORLIST-019: a project and what is in it are of that project, and other nodes are of none.
#[test]
fn project_when_a_node_is_in_a_project_should_be_the_project_file() {
    // Arrange
    let sample = SampleSolutionLoad::new();
    let tree = Arc::new(sample.tree());
    let of_app = Some(sample.project_path("Sample.App"));
    let cases = [("Sample.App", of_app.clone()), ("Models", of_app.clone()), ("Program.cs", of_app), ("Solution ", None)];

    // Act
    let projects = cases.each_ref().map(|(text, _)| {
        let node_id = node_called(&tree, text).expect("the solution has the node");
        SelectionSaving::new(Arc::clone(&tree), node_id).expect("the node is in the tree").project()
    });

    // Assert
    assert_eq!(projects, cases.map(|(_, expected)| expected));
}
