//! Unit tests for [`SolutionSession`].

use std::path::{Path, PathBuf};

use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome, ProjectItem};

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

/// Returns the evaluation of a project at `project_path` with the files `own.cs`, in a folder, and `Shared.cs`, linked from
/// outside the project.
fn project_with_a_linked_file(project_path: &Path) -> ProjectEvaluationOutcome {
    let folder = project_path.parent().unwrap_or(project_path);
    let item = |path: PathBuf, link: Option<&str>| ProjectItem {
        item_type: "Compile".to_owned(),
        path: path.to_string_lossy().into_owned(),
        link: link.map(str::to_owned),
        dependent_upon: None,
    };
    let project = EvaluatedProject {
        is_web_project: false,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: None,
        target_frameworks: Vec::new(),
        items: vec![item(folder.join("Models").join("own.cs"), None), item(Path::new("/solutions").join("Shared.cs"), Some("Links/Shared.cs"))],
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
    };
    ProjectEvaluationOutcome::Evaluated { project }
}

/// Returns the node of `tree` whose text is `text`, at any depth.
fn node_called(tree: &SolutionTree, text: &str) -> NodeId {
    let mut pending = vec![tree.root()];
    while let Some(node_id) = pending.pop() {
        if let Some(node) = tree.node(node_id) {
            if node.text() == text {
                return node_id;
            }
            pending.extend_from_slice(node.children());
        }
    }
    NodeId::new(usize::MAX)
}

#[test]
fn contains_file_when_projects_are_loaded_should_find_a_files_projects_and_solution_but_no_folder() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    let app_path = resolve_path(Path::new("/solutions"), "src/Sample.App/Sample.App.csproj");
    for project_path in [&app_path, &library_path()] {
        assert!(session.apply_project_outcome(project_path, project_with_a_linked_file(project_path)));
    }
    let tree = session.build_tree();
    let solution = Path::new("/solutions");
    let library_file = solution.join("Sample.Library").join("Models").join("own.cs");
    let cases = [
        ("a project's own file", library_file.clone(), [true, true, false, false]),
        (
            "the same file written with parent segments",
            solution.join("src").join("..").join("Sample.Library").join("Models").join("own.cs"),
            [true, true, false, false],
        ),
        ("a file linked into both projects", solution.join("Shared.cs"), [true, true, true, false]),
        ("a project file", library_path(), [true, true, false, false]),
        ("a file in a solution folder", solution.join("readme.md"), [true, false, false, false]),
        ("the solution file", solution.join("SampleSolution.slnx"), [true, false, false, false]),
        ("a file of no project", solution.join("Other.cs"), [false, false, false, false]),
    ];

    for (case, path, expected) in cases {
        // Act
        let nodes = ["Sample.Library", "Sample.App", "src"].map(|text| node_called(&tree, text));
        let [library, app, folder] = nodes.map(|node_id| tree.contains_file(node_id, &path));

        // Assert
        assert_eq!([tree.contains_file(tree.root(), &path), library, app, folder], expected, "case: {case}");
    }
    assert!(tree.contains_file(node_called(&tree, "readme.md"), &solution.join("readme.md")));
    assert!(!tree.contains_file(node_called(&tree, "readme.md"), &library_file));
    assert!(!tree.contains_file(NodeId::new(usize::MAX), &library_file));
}

#[test]
fn contains_file_when_a_loaded_project_fails_later_should_know_only_its_project_file() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    let library_file = Path::new("/solutions").join("Sample.Library").join("Models").join("own.cs");
    assert!(session.apply_project_outcome(&library_path(), project_with_a_linked_file(&library_path())));
    let before = session.build_tree();

    // Act
    let is_known = session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Failed { message: "broken".to_owned() });

    // Assert
    let after = session.build_tree();
    let failed = node_called(&after, "Sample.Library (failed to load)");
    assert!(is_known);
    assert!(before.contains_file(before.root(), &library_file), "an earlier tree keeps what it knew");
    assert!(!after.contains_file(after.root(), &library_file));
    assert!(!after.contains_file(failed, &library_file));
    assert!(after.contains_file(failed, &library_path()));
}

/// Returns a project that holds the files at `paths`, each relative to its folder or absolute.
fn project_with_files(paths: &[&str]) -> EvaluatedProject {
    EvaluatedProject {
        is_web_project: false,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: None,
        target_frameworks: Vec::new(),
        items: paths.iter().map(|path| ProjectItem { item_type: "Compile".to_owned(), path: (*path).to_owned(), link: None, dependent_upon: None }).collect(),
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
    }
}

/// Covers DOCWELL-013: the projects count in the order of their names whatever their case, folder, place in the file and state.
#[test]
fn project_position_when_projects_share_files_should_give_the_first_by_name_and_a_project_file_its_own() {
    // Arrange
    let text = r#"<Solution>
  <Project Path="zoo/Zebra.csproj" /><Project Path="b/beta.csproj" />
  <Folder Name="/zz/"><Project Path="a/Alpha.csproj" /><Project Path="c/Gamma.csproj" /></Folder>
</Solution>"#;
    let folder = Path::new("/solutions");
    let at = |relative: &str| resolve_path(folder, relative);
    let text_of = |relative: &str| at(relative).to_string_lossy().into_owned();
    let mut session = SolutionSession::new(SolutionFile::parse(Path::new("/solutions/Order.slnx"), text).expect("the solution file is valid"));
    let loading = session.build_tree();
    let shared = text_of("shared/Both.cs");
    let projects = [
        ("zoo/Zebra.csproj", project_with_files(&[&shared, &text_of("zoo/Zebra.cs"), &text_of("b/beta.csproj")])),
        ("b/beta.csproj", project_with_files(&[&shared])),
    ];
    for (path, project) in projects {
        session.apply_project_outcome(&at(path), ProjectEvaluationOutcome::Evaluated { project });
    }
    session.apply_project_outcome(&at("a/Alpha.csproj"), ProjectEvaluationOutcome::Failed { message: "broken".to_owned() });

    // Act
    let tree = session.build_tree();

    // Assert: Alpha failed to load and Gamma still loads, and both count.
    let cases = [
        ("a file of the last project", "zoo/Zebra.cs", Some(3)),
        ("the same file, written in another way", "b/../zoo/./Zebra.cs", Some(3)),
        ("a file of two projects", "shared/Both.cs", Some(1)),
        ("a project file that another project holds", "b/beta.csproj", Some(1)),
        ("the file of a project that failed", "a/Alpha.csproj", Some(0)),
        ("the file of a project that loads", "c/Gamma.csproj", Some(2)),
        ("a file in a project's folder that is not part of it", "zoo/Other.cs", None),
        ("the solution file", "Order.slnx", None),
    ];
    for (case, path, expected) in cases {
        assert_eq!(tree.project_position(&at(path)), expected, "{case}");
    }
    assert_eq!(loading.project_position(&at("zoo/Zebra.csproj")), Some(3), "a project file belongs to its project before that is loaded");
    assert_eq!(loading.project_position(&at("zoo/Zebra.cs")), None, "which files a project has is not known before it is loaded");
}

/// Covers FINDFILES-010: a search knows the files of a project and of the whole solution, without the projects' own files.
#[test]
fn files_below_when_the_node_is_a_project_or_the_root_should_return_the_files_that_it_holds() {
    // Arrange
    let text =
        r#"<Solution><Folder Name="/Docs/"><File Path="read me.txt" /></Folder><Project Path="a/Alpha.csproj" /><Project Path="b/Beta.csproj" /></Solution>"#;
    let folder = Path::new("/solutions");
    let at = |relative: &str| resolve_path(folder, relative);
    let text_of = |relative: &str| at(relative).to_string_lossy().into_owned();
    let mut session = SolutionSession::new(SolutionFile::parse(Path::new("/solutions/Order.slnx"), text).expect("the solution file is valid"));
    for (path, file) in [("a/Alpha.csproj", "a/Models/Item.cs"), ("b/Beta.csproj", "b/Cart.cs")] {
        session.apply_project_outcome(&at(path), ProjectEvaluationOutcome::Evaluated { project: project_with_files(&[&text_of(file)]) });
    }
    let tree = session.build_tree();
    let sorted = |node_id| {
        let mut files: Vec<PathBuf> = tree.files_below(node_id).map(Path::to_path_buf).collect();
        files.sort();
        files
    };

    // Act
    let project = tree.project_of(&at("a/Models/Item.cs")).expect("the file belongs to a project");

    // Assert
    assert_eq!(tree.node(project).and_then(|node| node.path()).cloned(), Some(at("a/Alpha.csproj")));
    assert_eq!(tree.project_of(&at("a/Other.cs")), None);
    assert_eq!(sorted(project), [at("a/Models/Item.cs")]);
    let mut all = ["a/Models/Item.cs", "b/Cart.cs", "read me.txt"].map(at);
    all.sort();
    assert_eq!(sorted(tree.root()), all);
}
