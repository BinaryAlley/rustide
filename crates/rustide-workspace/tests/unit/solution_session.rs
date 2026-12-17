//! Unit tests for [`SolutionSession`].

use std::path::{Path, PathBuf};

use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome};

use crate::{NodeId, NodeKind, ProjectKind, ProjectState, SolutionFile, SolutionNode, SolutionSession, SolutionTree, solution_file::resolve_path};

/// Returns the texts of `node_id`'s children.
fn child_texts(tree: &SolutionTree, node_id: NodeId) -> Vec<String> {
    tree.node(node_id).map_or_else(Vec::new, |node| node.children().iter().filter_map(|child| tree.node(*child)).map(|child| child.text().to_owned()).collect())
}

/// Returns a solution with a solution folder holding one project and a file, and one top-level project.
fn sample_solution() -> SolutionFile {
    let text = r#"<Solution>
  <Folder Name="/src/"><Project Path="src/Sample.App/Sample.App.csproj" /><File Path="readme.md" /></Folder>
  <Project Path="Sample.Library/Sample.Library.csproj" />
  <Folder Name="/build/" />
</Solution>"#;
    SolutionFile::parse(Path::new("/solutions/SampleSolution.slnx"), text).expect("the sample is a valid slnx file")
}

/// Returns the path of the sample's library project.
fn library_path() -> PathBuf {
    resolve_path(Path::new("/solutions"), "Sample.Library/Sample.Library.csproj")
}

#[test]
fn build_tree_when_projects_are_loading_should_show_folders_then_projects_with_the_count() {
    // Arrange
    let session = SolutionSession::new(sample_solution());

    // Act
    let tree = session.build_tree();

    // Assert
    assert_eq!(tree.node(tree.root()).map(SolutionNode::text), Some("Solution 'SampleSolution' (2 of 2 projects)"));
    assert_eq!(child_texts(&tree, tree.root()), ["build", "src", "Sample.Library"]);
    let source_folder = tree.node(tree.root()).and_then(|root| root.children().get(1).copied()).expect("the src folder exists");
    assert_eq!(child_texts(&tree, source_folder), ["Sample.App", "readme.md"]);
}

#[test]
fn apply_project_outcome_when_project_is_known_should_update_the_tree_and_version() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    let before = session.build_tree();
    let project = EvaluatedProject {
        is_web_project: false,
        is_test_project: true,
        is_sdk_style: true,
        properties_folder: None,
        target_frameworks: Vec::new(),
        items: Vec::new(),
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
    };

    // Act
    let is_known = session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Evaluated { project });

    // Assert
    let after = session.build_tree();
    assert!(is_known);
    assert!(after.version() > before.version());
    let library = after.node(after.root()).and_then(|root| root.children().last().copied()).and_then(|node| after.node(node)).expect("the library exists");
    assert_eq!(library.kind(), NodeKind::Project(ProjectKind::Test));
    assert_eq!(child_texts(&after, after.find(library.key()).expect("the library is in the tree")), ["Dependencies"]);
    assert!(matches!(session.project_state(&library_path()), Some(ProjectState::Loaded(_))));
}

#[test]
fn apply_project_outcome_when_evaluation_failed_should_mark_the_project_and_lower_the_count() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());

    // Act
    let is_known = session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Failed { message: "broken".to_owned() });

    // Assert
    let tree = session.build_tree();
    assert!(is_known);
    assert_eq!(tree.node(tree.root()).map(SolutionNode::text), Some("Solution 'SampleSolution' (1 of 2 projects)"));
    assert!(child_texts(&tree, tree.root()).contains(&"Sample.Library (failed to load)".to_owned()));
}

#[test]
fn apply_project_outcome_when_project_is_unknown_should_change_nothing() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    let before = session.clone();

    // Act
    let is_known = session.apply_project_outcome(Path::new("/elsewhere/Other.csproj"), ProjectEvaluationOutcome::Failed { message: "m".to_owned() });

    // Assert
    assert!(!is_known);
    assert_eq!(session, before);
}

#[test]
fn fail_loading_projects_when_called_should_fail_only_the_projects_still_loading() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Failed { message: "first".to_owned() });

    // Act
    session.fail_loading_projects("the host stopped");

    // Assert
    assert_eq!(session.project_state(&library_path()), Some(&ProjectState::Failed { message: "first".to_owned() }));
    let tree = session.build_tree();
    assert_eq!(tree.node(tree.root()).map(SolutionNode::text), Some("Solution 'SampleSolution' (0 of 2 projects)"));
    assert_eq!(session.solution().name(), "SampleSolution");
}
