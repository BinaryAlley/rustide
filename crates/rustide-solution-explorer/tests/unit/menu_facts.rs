//! Unit tests for [`MenuFacts`]. What depends on a loaded project is tested with the menus in `tests/integration/context_menus.rs`.

use std::{cell::Cell, path::Path, sync::Arc};

use rustide_workspace::{NodeId, SolutionFile, SolutionNode, SolutionSession};

use crate::{
    explorer_tree::ExplorerTree,
    menu_facts::{HeldProjects, MenuFacts, NodeContents, NodeOwner},
};

/// Returns a solution whose folder `src` holds a project only in its folder `tools`, and whose folder `docs` holds a file and no project.
fn sample_session() -> SolutionSession {
    let text = r#"<Solution>
  <Folder Name="/docs/"><File Path="readme.md" /></Folder>
  <Folder Name="/src/"><File Path="notes.md" /></Folder>
  <Folder Name="/src/empty/" />
  <Folder Name="/src/tools/"><Project Path="Shop/Shop.csproj" /></Folder>
</Solution>"#;
    SolutionSession::new(SolutionFile::parse(Path::new("/solutions/Sample.slnx"), text).expect("the sample is a valid slnx file"))
}

/// Returns the node of `tree` whose text starts with `text`.
fn node_called(tree: &ExplorerTree, text: &str) -> NodeId {
    let mut pending = vec![tree.solution_tree().root()];
    while let Some(node_id) = pending.pop() {
        let node = tree.node(node_id).expect("the node is in the tree");
        if node.text().starts_with(text) {
            return node_id;
        }
        pending.extend_from_slice(node.children());
    }
    panic!("no node is called {text}")
}

/// Covers SECTX-010 and SECTX-029: a solution folder holds the projects of the folders below it too, whether they are loaded or not, and only a project that
/// failed changes the menu of the solution.
#[test]
fn of_node_when_projects_are_loading_or_failed_should_tell_what_the_node_holds() {
    // Arrange
    let loading = sample_session();
    let mut failed = sample_session();
    failed.fail_loading_projects("the language host stopped");
    let cases = [
        ("Solution", [NodeContents::Plain, NodeContents::FailedProject]),
        ("src", [NodeContents::Project, NodeContents::Project]),
        ("tools", [NodeContents::Project, NodeContents::Project]),
        ("empty", [NodeContents::Plain, NodeContents::Plain]),
        ("docs", [NodeContents::Plain, NodeContents::Plain]),
        ("readme.md", [NodeContents::Plain, NodeContents::Plain]),
    ];

    for (text, expected) in cases {
        // Act
        let contents = [&loading, &failed].map(|session| {
            let tree = ExplorerTree::full(Arc::new(session.build_tree()));
            MenuFacts::of_node(&tree, session, node_called(&tree, text), |_| false).map(|facts| facts.contents)
        });

        // Assert
        assert_eq!(contents, expected.map(Some), "case: {text}");
    }
}

/// Covers SECTX-053 and SECTX-010: a folder and the solution tell whether there is a project to unload or to load, and an unloaded one is nothing to build.
#[test]
fn of_node_when_a_project_was_unloaded_should_tell_that_it_can_be_loaded() {
    // Arrange
    let loading = sample_session();
    let mut unloaded = sample_session();
    let project = unloaded.solution().project_paths();
    for path in &project {
        unloaded.unload(path);
    }
    let held = |has_loaded, has_not_loaded| HeldProjects { has_loaded, has_not_loaded };
    let cases = [
        ("Solution", [(NodeContents::Plain, held(false, false)), (NodeContents::Plain, held(false, true))]),
        ("src", [(NodeContents::Project, held(true, false)), (NodeContents::Plain, held(false, true))]),
        ("docs", [(NodeContents::Plain, held(false, false)), (NodeContents::Plain, held(false, false))]),
    ];

    for (text, expected) in cases {
        // Act
        let found = [&loading, &unloaded].map(|session| {
            let tree = ExplorerTree::full(Arc::new(session.build_tree()));
            MenuFacts::of_node(&tree, session, node_called(&tree, text), |_| false).map(|facts| (facts.contents, facts.held))
        });

        // Assert
        assert_eq!(found, expected.map(Some), "case: {text}");
    }
}

/// Covers SECTX-012 and SECTX-039: what is in a solution folder belongs to the solution, and a project that is loading counts as one of the newer style.
#[test]
fn of_node_when_a_node_is_in_no_project_should_say_that_it_belongs_to_the_solution() {
    // Arrange
    let session = sample_session();
    let tree = ExplorerTree::full(Arc::new(session.build_tree()));
    let cases = [
        ("Solution", NodeOwner::Solution, true),
        ("docs", NodeOwner::Solution, false),
        ("readme.md", NodeOwner::Solution, false),
        ("Shop", NodeOwner::Project, false),
    ];

    for (text, owner, is_expanded) in cases {
        let node_id = node_called(&tree, text);
        let kind = tree.node(node_id).map(SolutionNode::kind).expect("the node is in the tree");

        // Act
        let facts = MenuFacts::of_node(&tree, &session, node_id, |_| false);

        // Assert
        assert_eq!(facts, Some(MenuFacts { owner, ..MenuFacts::new(kind, is_expanded) }), "case: {text}");
    }
}

/// Covers SECTX-004: the clipboard belongs to all programs, so it is left alone where nothing can be pasted whatever it holds.
#[test]
fn of_node_when_files_cannot_go_to_the_node_should_not_read_the_clipboard() {
    // Arrange
    let session = sample_session();
    let tree = ExplorerTree::full(Arc::new(session.build_tree()));

    for text in ["Solution", "docs", "readme.md", "Shop"] {
        let is_read = Cell::new(false);

        // Act
        let facts = MenuFacts::of_node(&tree, &session, node_called(&tree, text), |is_wanted| {
            is_read.set(true);
            is_wanted(Path::new("/elsewhere/Lamp.cs"))
        });

        // Assert
        assert_eq!(facts.map(|facts| (facts.can_paste, is_read.get())), Some((false, false)), "case: {text}");
    }
}

#[test]
fn of_node_when_the_tree_has_no_such_node_should_return_none() {
    // Arrange
    let removed = node_called(&ExplorerTree::full(Arc::new(sample_session().build_tree())), "Shop");
    let empty = SolutionSession::new(SolutionFile::parse(Path::new("/solutions/Sample.slnx"), "<Solution />").expect("the sample is a valid slnx file"));
    let tree = ExplorerTree::full(Arc::new(empty.build_tree()));

    // Act
    let facts = MenuFacts::of_node(&tree, &empty, removed, |_| false);

    // Assert
    assert_eq!(facts, None);
}
