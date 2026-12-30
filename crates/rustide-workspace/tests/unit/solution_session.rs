//! Unit tests for [`SolutionSession`].

use std::{
    fs,
    path::{Path, PathBuf},
    slice,
    sync::Arc,
};

use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome, ProjectItem};
use tempfile::TempDir;

use crate::{
    ChangedFiles, FileNestingChoice, FileNestingSet, FolderListing, LoadedProject, NodeId, NodeKey, NodeKind, ProjectKind, ProjectState, SolutionFile,
    SolutionNode, SolutionSession, SolutionTree, fixtures::project_of, solution_file::resolve_path,
};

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

/// Covers SETREE-027 and SETREE-038: hyphens at the beginning of the names of solution folders, projects and files do not count.
#[test]
fn build_tree_when_names_begin_with_a_hyphen_should_order_them_by_the_letters_after_it() {
    // Arrange
    let text = r#"<Solution>
  <Folder Name="/src/" /><Folder Name="/-docs/" /><Folder Name="/build/" />
  <Project Path="b/Beta.csproj" /><Project Path="a/-Alpha.csproj" /><Project Path="c/-Gamma.csproj" />
  <File Path="notes.md" /><File Path="-readme.md" /><File Path="_first.md" />
</Solution>"#;
    let solution = SolutionFile::parse(Path::new("/solutions/Order.slnx"), text).expect("the sample is a valid slnx file");

    // Act
    let tree = SolutionSession::new(solution).build_tree();

    // Assert
    let expected = ["build", "-docs", "src", "-Alpha", "Beta", "-Gamma", "_first.md", "notes.md", "-readme.md"];
    assert_eq!(child_texts(&tree, tree.root()), expected);
}

/// Covers SENEST-005: another choice gives a new tree with the same files, all under the same keys, and the same choice changes nothing.
#[test]
fn set_file_nesting_when_the_choice_changes_should_give_a_newer_tree_with_the_same_keys() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    let folder = library_path().parent().map(Path::to_path_buf).expect("the project has a folder");
    let paths = ["settings.json", "settings.Development.json"].map(|name| folder.join(name));
    let project = project_of(&[&paths[0], &paths[1]]);
    session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Evaluated { project: Box::new(project) });
    let web = FileNestingChoice { is_on: true, set: FileNestingSet::Web };
    let before = session.build_tree();

    // Act
    session.set_file_nesting(web);
    let version = session.version();
    session.set_file_nesting(web);

    // Assert
    let after = session.build_tree();
    let library = NodeKey::new(format!("project|{}", library_path().to_string_lossy()));
    let key = library.child("settings.Development.json");
    let parent_text = |tree: &SolutionTree| {
        let parent = tree.find(&key).and_then(|node_id| tree.node(node_id)).and_then(SolutionNode::parent);
        parent.and_then(|node_id| tree.node(node_id)).map(|node| node.text().to_owned())
    };
    assert_eq!((session.file_nesting(), after.file_nesting(), before.file_nesting()), (web, web, FileNestingChoice::default()));
    assert!(after.version() > before.version());
    assert_eq!(session.version(), version, "the same choice again changes nothing");
    assert_eq!([parent_text(&before), parent_text(&after)], ["Sample.Library", "settings.json"].map(|text| Some(text.to_owned())));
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
        root_namespace: None,
        language_version: None,
        item_patterns: Vec::new(),
        items: Vec::new(),
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore: None,
        input_files: None,
        assembly_name: None,
    };

    // Act
    let is_known = session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Evaluated { project: Box::new(project) });

    // Assert
    let after = session.build_tree();
    assert!(is_known);
    assert!(after.version() > before.version());
    let library = after.node(after.root()).and_then(|root| root.children().last().copied()).and_then(|node| after.node(node)).expect("the library exists");
    assert_eq!(library.kind(), NodeKind::Project(ProjectKind::Test));
    assert_eq!(child_texts(&after, after.find(library.key()).expect("the library is in the tree")), ["Dependencies"]);
    assert!(matches!(session.project_state(&library_path()), Some(ProjectState::Loaded(_))));
}

/// Covers SECTX-010 and SECTX-026: a project counts from when it is known what became of it, and as what it is now.
#[test]
fn has_test_project_and_has_failed_project_when_projects_are_reported_should_follow_what_is_known_of_them() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    let library = |is_test_project| ProjectEvaluationOutcome::Evaluated { project: Box::new(EvaluatedProject { is_test_project, ..project_of(&[]) }) };
    let outcomes = [
        ("not a test project", library(false), (false, false)),
        ("a test project", library(true), (true, false)),
        ("a project that failed", ProjectEvaluationOutcome::Failed { message: "broken".to_owned() }, (false, true)),
    ];
    let at_first = (session.has_test_project(), session.has_failed_project());

    for (case, outcome, expected) in outcomes {
        session.apply_project_outcome(&library_path(), outcome);

        // Act
        let known = (session.has_test_project(), session.has_failed_project());

        // Assert
        assert_eq!(known, expected, "case: {case}");
    }
    assert_eq!(at_first, (false, false), "both projects are still loading");
}

/// Covers FILEOP-129: the files of solution folders are the solution's own, wherever their path is written with `..`, and those of projects are not.
#[test]
fn is_solution_item_when_the_solution_file_names_a_file_should_say_so() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    let source = library_path().with_file_name("Lamp.cs");
    session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Evaluated { project: Box::new(project_of(&[&source])) });
    let tree = session.build_tree();
    let readme = resolve_path(Path::new("/solutions"), "readme.md");
    let cases = [(readme, true), (resolve_path(Path::new("/solutions"), "src").join("..").join("readme.md"), true), (source, false)];

    for (path, expected) in cases {
        // Act
        let is_solution_item = tree.is_solution_item(&path);

        // Assert
        assert_eq!(is_solution_item, expected, "{}", path.display());
    }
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
    assert!(child_texts(&tree, tree.root()).contains(&"Sample.Library (unloaded)".to_owned()));
}

/// Covers SETREE-042: below a project that failed to load there is one row, which repeats its text and stands for no file.
#[test]
fn build_tree_when_a_project_failed_to_load_should_have_one_row_below_it_that_repeats_its_text() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Failed { message: "broken".to_owned() });

    // Act
    let tree = session.build_tree();

    // Assert
    let failed = node_called(&tree, "Sample.Library (unloaded)");
    assert_eq!(child_texts(&tree, failed), ["Sample.Library (unloaded)"]);
    let row = tree.node(failed).and_then(|project| tree.node(*project.children().first()?)).expect("the project has a row below it");
    assert_eq!((row.path(), row.children()), (None, &[][..]));
    assert_ne!(Some(row.key()), tree.node(failed).map(SolutionNode::key));
}

/// Covers SETREE-027: projects that failed to load come after the others of the same solution folder, in the order of names, and before its files.
#[test]
fn build_tree_when_projects_failed_to_load_should_place_them_after_the_others() {
    // Arrange
    let text = r#"<Solution>
  <Folder Name="/src/"><Project Path="d/Delta.csproj" /><Project Path="e/Epsilon.csproj" /><File Path="notes.md" /></Folder>
  <Project Path="b/Beta.csproj" /><Project Path="a/alpha.csproj" /><Project Path="c/Core.csproj" />
</Solution>"#;
    let mut session = SolutionSession::new(SolutionFile::parse(Path::new("/solutions/Order.slnx"), text).expect("the sample is a valid slnx file"));
    for path in ["b/Beta.csproj", "a/alpha.csproj", "d/Delta.csproj"] {
        let path = resolve_path(Path::new("/solutions"), path);
        assert!(session.apply_project_outcome(&path, ProjectEvaluationOutcome::Failed { message: "broken".to_owned() }));
    }

    // Act
    let tree = session.build_tree();

    // Assert
    assert_eq!(child_texts(&tree, tree.root()), ["src", "Core", "alpha (unloaded)", "Beta (unloaded)"]);
    assert_eq!(child_texts(&tree, node_called(&tree, "src")), ["Epsilon", "Delta (unloaded)", "notes.md"]);
}

/// Covers SECTX-056 and SETREE-042: an unloaded project keeps its place among the others, counts as not loaded, and the row below it says that it is unloaded.
#[test]
fn unload_when_the_project_is_loaded_should_keep_its_place_and_lower_the_count() {
    // Arrange
    let text = r#"<Solution><Project Path="b/Beta.csproj" /><Project Path="a/Alpha.csproj" /><Project Path="c/Core.csproj" /></Solution>"#;
    let mut session = SolutionSession::new(SolutionFile::parse(Path::new("/solutions/Order.slnx"), text).expect("the sample is a valid slnx file"));
    let [alpha, beta] = ["a/Alpha.csproj", "b/Beta.csproj"].map(|path| resolve_path(Path::new("/solutions"), path));
    let source = beta.with_file_name("Lamp.cs");
    for project in [&alpha, &beta] {
        assert!(session.apply_project_outcome(project, ProjectEvaluationOutcome::Evaluated { project: Box::new(project_of(&[&source])) }));
    }
    let version = session.version();

    // Act
    let known = session.unload(&beta);

    // Assert
    assert!(matches!(known, Some(ProjectState::Loaded(_))), "unexpected state: {known:?}");
    assert!(session.version() > version);
    let tree = session.build_tree();
    assert_eq!(tree.node(tree.root()).map(SolutionNode::text), Some("Solution 'Order' (2 of 3 projects)"));
    assert_eq!(child_texts(&tree, tree.root()), ["Alpha", "Beta (unloaded)", "Core"]);
    let node = node_called(&tree, "Beta (unloaded)");
    assert_eq!(tree.node(node).map(SolutionNode::kind), Some(NodeKind::UnloadedProject));
    assert_eq!(child_texts(&tree, node), ["The project file is unloaded."]);
    assert!(!tree.is_loaded_project(node));
    assert_eq!((session.unloaded_projects(), session.has_failed_project()), (vec![beta], false));
}

/// Covers SECTX-056 and SECTX-059: what is found out about a project after it was unloaded changes nothing, and unloading it again does not either.
#[test]
fn apply_project_outcome_when_the_project_was_unloaded_meanwhile_should_change_nothing() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    session.unload(&library_path());
    let before = session.clone();

    // Act
    let is_taken = session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Evaluated { project: Box::new(project_of(&[])) });

    // Assert
    session.mark_unreadable(&library_path(), "broken".to_owned());
    session.fail_loading_projects("the host stopped");
    assert_eq!((is_taken, session.unload(&library_path())), (false, None));
    assert_eq!(session.project_state(&library_path()), before.project_state(&library_path()));
    assert_eq!(session.unload(Path::new("/solutions/Unknown.csproj")), None);
}

/// Covers SECTX-050: an unloaded project and one that failed are loading again, and one that is loaded or loading stays as it is.
#[test]
fn begin_loading_when_the_project_is_not_loaded_should_make_it_load() {
    // Arrange
    let evaluated = ProjectEvaluationOutcome::Evaluated { project: Box::new(project_of(&[])) };
    let failed = ProjectEvaluationOutcome::Failed { message: "broken".to_owned() };
    let mut unloaded = SolutionSession::new(sample_solution());
    unloaded.unload(&library_path());
    let cases = [("unloaded", unloaded, None, true), ("failed", SolutionSession::new(sample_solution()), Some(failed), true)];
    let others =
        [("loading", SolutionSession::new(sample_solution()), None, false), ("loaded", SolutionSession::new(sample_solution()), Some(evaluated), false)];

    for (case, mut session, outcome, expected) in cases.into_iter().chain(others) {
        if let Some(outcome) = outcome {
            session.apply_project_outcome(&library_path(), outcome);
        }
        let before = session.project_state(&library_path()).cloned();

        // Act
        let has_begun = session.begin_loading(&library_path());

        // Assert
        assert_eq!(has_begun, expected, "case: {case}");
        let after = session.project_state(&library_path()).cloned();
        assert_eq!(after, if expected { Some(ProjectState::Loading) } else { before }, "case: {case}");
    }
}

/// Covers SETOOL-027: the choice to show all files outlasts unloading, and what was read of the folder does not, also when it arrives while nobody follows it.
#[test]
fn unload_when_the_project_shows_all_files_should_keep_the_choice_and_forget_the_folder() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    let folder = library_path().parent().expect("the project is in a folder").to_path_buf();
    let other = folder.with_file_name("src").join("Sample.App");
    session.show_all_files(&library_path());
    session.show_all_files(&other.join("Sample.App.csproj"));
    let listed = |place: &Path| (place.to_path_buf(), FolderListing::read(place));
    session.set_folder_listings(vec![listed(&folder), listed(&folder.join("bin")), listed(&other)]);

    // Act
    session.unload(&library_path());
    let known_while_unloaded: Vec<PathBuf> = session.shown_disk().listed_folders().map(Path::to_path_buf).collect();
    session.set_folder_listings(vec![listed(&folder)]);
    session.begin_loading(&library_path());

    // Assert
    assert_eq!(known_while_unloaded, slice::from_ref(&other));
    assert_eq!(session.shown_disk().listed_folders().collect::<Vec<_>>(), [other]);
    assert!(session.shown_disk().is_shown_for(&library_path()));
}

/// Covers SECTX-058: a change of an unloaded project's file, or of one that any project could read, does not have that project evaluated.
#[test]
fn projects_made_from_when_a_project_is_unloaded_should_leave_it_out() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    session.unload(&library_path());
    let shared = resolve_path(Path::new("/solutions"), "Directory.Build.props");
    let files = ChangedFiles::on_disk([library_path().as_path(), shared.as_path()]);

    // Act
    let projects = session.projects_made_from(&files);

    // Assert
    assert_eq!(projects, [resolve_path(Path::new("/solutions"), "src/Sample.App/Sample.App.csproj")]);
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
        root_namespace: None,
        language_version: None,
        item_patterns: Vec::new(),
        items: vec![item(folder.join("Models").join("own.cs"), None), item(Path::new("/solutions").join("Shared.cs"), Some("Links/Shared.cs"))],
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore: None,
        input_files: None,
        assembly_name: None,
    };
    ProjectEvaluationOutcome::Evaluated { project: Box::new(project) }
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

/// Covers SETREE-019 and SETREE-029: a project that the solution file names with a path that goes up shows its folders
/// like any other. The language host reports each file by its full path, which has no parent segments.
#[test]
fn build_tree_when_a_project_lies_outside_the_solution_folder_should_show_its_files_in_their_folders() {
    // Arrange
    let text = r#"<Solution><Project Path="../tests/Sample.Tests/Sample.Tests.csproj" /></Solution>"#;
    let solution = SolutionFile::parse(Path::new("/solutions/src/SampleSolution.slnx"), text).expect("the sample is a valid slnx file");
    let project_path = solution.project_paths().first().cloned().expect("the solution has one project");
    let reported_path = Path::new("/solutions").join("tests").join("Sample.Tests").join("Sample.Tests.csproj");
    let mut session = SolutionSession::new(solution);

    // Act
    let is_known = session.apply_project_outcome(&project_path, project_with_a_linked_file(&reported_path));

    // Assert
    let tree = session.build_tree();
    let project_children = child_texts(&tree, node_called(&tree, "Sample.Tests"));
    assert!(is_known);
    assert!(project_children.contains(&"Models".to_owned()), "children: {project_children:?}");
    assert!(!project_children.contains(&"own.cs".to_owned()), "children: {project_children:?}");
    assert_eq!(child_texts(&tree, node_called(&tree, "Models")), ["own.cs"]);
}

/// Covers SETREE-019: a language host may name a project as the solution file does, with a path that goes up. The session knows the project by where it
/// is, so what the host reports reaches it, and its files show in their folders.
#[test]
fn apply_project_outcome_when_the_host_names_the_project_with_parent_segments_should_load_that_project() {
    // Arrange
    let text = r#"<Solution><Project Path="../tests/Sample.Tests/Sample.Tests.csproj" /></Solution>"#;
    let solution = SolutionFile::parse(Path::new("/solutions/src/SampleSolution.slnx"), text).expect("the sample is a valid slnx file");
    let known_path = solution.project_paths().first().cloned().expect("the solution has one project");
    let named_by_the_host = Path::new("/solutions").join("src").join("..").join("tests").join("Sample.Tests").join("Sample.Tests.csproj");
    let mut session = SolutionSession::new(solution);

    // Act
    let is_known = session.apply_project_outcome(&named_by_the_host, project_with_a_linked_file(&known_path));

    // Assert
    let tree = session.build_tree();
    let project_children = child_texts(&tree, node_called(&tree, "Sample.Tests"));
    assert!(is_known);
    assert!(matches!(session.project_state(&known_path), Some(ProjectState::Loaded(_))));
    assert!(project_children.contains(&"Models".to_owned()), "children: {project_children:?}");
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
    let failed = node_called(&after, "Sample.Library (unloaded)");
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
        root_namespace: None,
        language_version: None,
        items: paths.iter().map(|path| ProjectItem { item_type: "Compile".to_owned(), path: (*path).to_owned(), link: None, dependent_upon: None }).collect(),
        item_patterns: Vec::new(),
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore: None,
        input_files: None,
        assembly_name: None,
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
        session.apply_project_outcome(&at(path), ProjectEvaluationOutcome::Evaluated { project: Box::new(project) });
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
        session.apply_project_outcome(&at(path), ProjectEvaluationOutcome::Evaluated { project: Box::new(project_with_files(&[&text_of(file)])) });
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

/// Returns a session in which both projects of the sample are loaded, each with one file.
fn loaded_session() -> SolutionSession {
    let mut session = SolutionSession::new(sample_solution());
    for (project_path, file) in [(library_path(), "Models/Customer.cs"), (app_path(), "Program.cs")] {
        let file_path = project_path.with_file_name(file);
        session.apply_project_outcome(&project_path, ProjectEvaluationOutcome::Evaluated { project: Box::new(project_of(&[&file_path])) });
    }
    session
}

/// Returns the path of the sample's app project.
fn app_path() -> PathBuf {
    resolve_path(Path::new("/solutions"), "src/Sample.App/Sample.App.csproj")
}

/// Returns the loaded project at `path`, if it is one.
fn project_at(session: &SolutionSession, path: &Path) -> Option<Arc<LoadedProject>> {
    match session.project_state(path) {
        Some(ProjectState::Loaded(project)) => Some(Arc::clone(project)),
        Some(ProjectState::Loading | ProjectState::Failed { .. } | ProjectState::Outdated { .. } | ProjectState::Unloaded) | None => None,
    }
}

/// Returns the texts of the rows under `folder`, written with `/`, of the project at `project_path`; an empty one is the project itself.
fn texts_under(tree: &SolutionTree, project_path: &Path, folder: &str) -> Vec<String> {
    let project_key = NodeKey::new(format!("project|{}", project_path.to_string_lossy()));
    let key = folder.split('/').filter(|name| !name.is_empty()).fold(project_key, |key, name| key.child(name));
    tree.find(&key).map_or_else(Vec::new, |node| child_texts(tree, node))
}

/// Covers FILEOP-012 and FILEOP-194: the tree has the new items at once, each of the kind its pattern says, and only the project that holds them changes.
#[test]
fn add_items_when_a_project_takes_them_should_change_that_project_alone() {
    // Arrange
    let mut session = loaded_session();
    let before = session.build_tree();
    let library = project_at(&session, &library_path()).expect("the library is loaded");
    let app = project_at(&session, &app_path()).expect("the app is loaded");
    let files = ["Models/Order.cs", "notes.txt"].map(|name| library_path().with_file_name(name));
    let folders = [library_path().with_file_name("Data")];

    // Act
    let changed = session.add_items(&files, &folders);

    // Assert
    let after = session.build_tree();
    let changed_library = project_at(&session, &library_path()).expect("the library is still loaded");
    assert_eq!(changed, [library_path()]);
    assert!(after.version() > before.version());
    assert_eq!(texts_under(&after, &library_path(), ""), ["Dependencies", "Data", "Models", "notes.txt"]);
    assert_eq!(texts_under(&after, &library_path(), "Models"), ["Customer.cs", "Order.cs"]);
    assert!(project_at(&session, &app_path()).is_some_and(|now| Arc::ptr_eq(&app, &now)), "no other project is touched");
    assert!(!Arc::ptr_eq(&library, &changed_library), "a clone of the session that a tree is built from keeps what it had");
    let added: Vec<&str> = changed_library.items.iter().skip(1).map(|item| item.item_type.as_str()).collect();
    assert_eq!(added, ["Compile", "None", "Folder"]);
}

/// Covers the edge case "Two projects in one folder".
#[test]
fn add_items_when_two_projects_hold_the_folder_should_change_both() {
    // Arrange
    let text = r#"<Solution><Project Path="Shared/One.csproj" /><Project Path="Shared/Two.csproj" /><Project Path="Other/Other.csproj" /></Solution>"#;
    let solution = SolutionFile::parse(Path::new("/solutions/Shared.slnx"), text).expect("the sample is a valid slnx file");
    let [one, two, other] = ["Shared/One.csproj", "Shared/Two.csproj", "Other/Other.csproj"].map(|path| resolve_path(Path::new("/solutions"), path));
    let mut session = SolutionSession::new(solution);
    for project_path in [&one, &two, &other] {
        session.apply_project_outcome(project_path, ProjectEvaluationOutcome::Evaluated { project: Box::new(project_of(&[])) });
    }

    // Act
    let mut changed = session.add_items(&[one.with_file_name("Order.cs")], &[]);

    // Assert
    changed.sort();
    assert_eq!(changed, [one, two]);
}

#[test]
fn add_items_when_no_loaded_project_takes_them_should_change_nothing() {
    // Arrange
    let mut session = loaded_session();
    session.apply_project_outcome(&app_path(), ProjectEvaluationOutcome::Failed { message: "broken".to_owned() });
    let before = session.clone();
    let cases = [
        ("a folder the project leaves out", library_path().with_file_name("obj/Order.cs")),
        ("a project that failed to load", app_path().with_file_name("Order.cs")),
        ("no project's folder", PathBuf::from("/elsewhere/Order.cs")),
        ("a folder whose name only begins like a project's", resolve_path(Path::new("/solutions"), "Sample.Library2/Order.cs")),
        ("a file the project has already", library_path().with_file_name("Models/Customer.cs")),
    ];

    for (case, file) in cases {
        // Act
        let changed = session.add_items(&[file], &[]);

        // Assert
        assert_eq!(changed, Vec::<PathBuf>::new(), "case: {case}");
        assert_eq!(session, before, "case: {case}");
    }
}

/// Covers OUTSIDE-066: only the projects that hold the files are revised, and the tree shows it before anything was evaluated.
#[test]
fn revise_when_a_file_was_added_should_change_that_project_alone() {
    // Arrange
    let mut session = loaded_session();
    let before = session.build_tree();
    let app = project_at(&session, &app_path()).expect("the app is loaded");
    let order = library_path().with_file_name("Order.cs");
    let revisions = session.compare(&ChangedFiles::new([order.clone()], []));

    // Act
    let are_taken: Vec<bool> = revisions.iter().map(|revision| session.revise(revision)).collect();

    // Assert
    let after = session.build_tree();
    let [revision] = revisions.as_slice() else { panic!("one project changes: {revisions:?}") };
    assert_eq!((revision.project_path(), revision.new_sources()), (library_path().as_path(), [order].as_slice()));
    assert_eq!(are_taken, [true]);
    assert!(after.version() > before.version());
    assert_eq!(texts_under(&after, &library_path(), ""), ["Dependencies", "Models", "Order.cs"]);
    assert!(project_at(&session, &app_path()).is_some_and(|now| Arc::ptr_eq(&app, &now)), "no other project is touched");
}

/// Covers OUTSIDE-066 and AGENTS.md rule 25: a comparison with a project that was read again meanwhile, or that is gone, says nothing about it any more.
#[test]
fn revise_when_the_project_was_read_again_meanwhile_should_change_nothing() {
    // Arrange
    let mut session = loaded_session();
    let revisions = session.compare(&ChangedFiles::new([library_path().with_file_name("Order.cs")], []));
    let revision = revisions.first().expect("the library changes");
    let mut without_projects = SolutionSession::new(sample_solution());
    session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Evaluated { project: Box::new(project_of(&[])) });
    let before = session.clone();

    // Act
    let is_taken = session.revise(revision);

    // Assert
    assert!(!is_taken);
    assert_eq!(session, before);
    assert!(!without_projects.revise(revision), "the project is loading");
}

/// Covers SOLSTATE-002: the folder in which Rustide remembers things does not show, whether the solution file names something in it or a project beside it
/// takes every file there is.
#[test]
fn build_tree_when_something_is_in_the_folder_of_remembered_things_should_not_show_it() {
    // Arrange
    let text = r#"<Solution>
  <Folder Name="/Items/"><File Path=".rt/Shop.slnx/documents.json" /><File Path="notes.txt" /><File Path=".rtf/more.txt" /></Folder>
  <Project Path="Shop.csproj" />
</Solution>"#;
    let solution_path = Path::new("/solutions/Shop.slnx");
    let mut session = SolutionSession::new(SolutionFile::parse(solution_path, text).expect("the solution is valid"));
    let files = [".rt/.gitignore", ".rt/Shop.slnx/builds/a.json", "Cart.cs"].map(|file| resolve_path(Path::new("/solutions"), file));
    let project = project_of(&files.each_ref().map(PathBuf::as_path));

    // Act
    let is_known = session
        .apply_project_outcome(&resolve_path(Path::new("/solutions"), "Shop.csproj"), ProjectEvaluationOutcome::Evaluated { project: Box::new(project) });

    // Assert
    let tree = session.build_tree();
    let [items, shown] = ["Items", "Shop"].map(|name| {
        let root = tree.node(tree.root()).expect("the tree has a root");
        let found = root.children().iter().copied().find(|child| tree.node(*child).is_some_and(|node| node.text() == name));
        child_texts(&tree, found.expect("the node is in the tree"))
    });
    assert!(is_known);
    assert_eq!(items, ["more.txt", "notes.txt"]);
    assert_eq!(shown, ["Dependencies", "Cart.cs"]);
}

/// Covers REFS-006: the tree shows the change before the language host has read the project again.
#[test]
fn change_references_when_the_project_is_loaded_should_show_the_change_in_the_next_tree() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    let [maps, core] = ["River.Maps/River.Maps.csproj", "River.Core/River.Core.csproj"].map(|name| resolve_path(Path::new("/solutions"), name));
    let project = EvaluatedProject { project_references: vec![core.to_string_lossy().into_owned()], ..project_of(&[]) };
    session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Evaluated { project: Box::new(project) });
    let before = session.version();

    // Act
    let is_changed = session.change_references(&library_path(), slice::from_ref(&maps), slice::from_ref(&core));

    // Assert
    assert!(is_changed && session.version() > before);
    let Some(ProjectState::Loaded(changed)) = session.project_state(&library_path()) else { panic!("the project was loaded") };
    assert_eq!(changed.project_references, [maps.to_string_lossy()]);
}

/// Covers REFS-006.
#[test]
fn change_references_when_nothing_changes_should_keep_the_version() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    let core = resolve_path(Path::new("/solutions"), "River.Core/River.Core.csproj");
    let is_loading_changed = session.change_references(&library_path(), slice::from_ref(&core), &[]);
    let project = EvaluatedProject { project_references: vec![core.to_string_lossy().into_owned()], ..project_of(&[]) };
    session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Evaluated { project: Box::new(project) });
    let before = session.version();

    // Act
    let is_changed = session.change_references(&library_path(), slice::from_ref(&core), &[library_path()]);

    // Assert
    assert_eq!((is_loading_changed, is_changed, session.version()), (false, false, before));
}

/// Covers NEWPROJ-050: what is known of the other projects stays when one is added, and only the new one has to be read.
#[test]
fn replace_solution_when_a_project_was_added_should_keep_the_known_projects_and_return_the_new_one() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Failed { message: "broken".to_owned() });
    let before = session.version();
    let text = r#"<Solution>
  <Folder Name="/src/"><Project Path="src/Sample.App/Sample.App.csproj" /><Project Path="Tools/Tools.csproj" /></Folder>
  <Project Path="Sample.Library/Sample.Library.csproj" />
</Solution>"#;
    let solution = SolutionFile::parse(Path::new("/solutions/SampleSolution.slnx"), text).expect("the text is a valid slnx file");

    // Act
    let added = session.replace_solution(solution);

    // Assert
    let tools = resolve_path(Path::new("/solutions"), "Tools/Tools.csproj");
    let tree = session.build_tree();
    let source_folder = tree.node(tree.root()).and_then(|root| root.children().first().copied()).expect("the src folder exists");
    assert_eq!(added, vec![tools.clone()]);
    assert_eq!(session.project_state(&tools), Some(&ProjectState::Loading));
    assert_eq!(session.project_state(&library_path()), Some(&ProjectState::Failed { message: "broken".to_owned() }));
    assert!(session.version() > before);
    assert_eq!(child_texts(&tree, source_folder), ["Sample.App", "Tools"]);
}

/// A solution file that names a project twice, as another program may write it, has it once.
#[test]
fn replace_solution_when_a_known_project_is_named_twice_should_keep_what_is_known_of_it() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Failed { message: "broken".to_owned() });
    let project = r#"<Project Path="Sample.Library/Sample.Library.csproj" />"#;
    let text = format!("<Solution>{project}{project}</Solution>");
    let solution = SolutionFile::parse(Path::new("/solutions/SampleSolution.slnx"), &text).expect("the text is a valid slnx file");

    // Act
    let added = session.replace_solution(solution);

    // Assert
    assert_eq!(added, Vec::<PathBuf>::new());
    assert_eq!(session.project_state(&library_path()), Some(&ProjectState::Failed { message: "broken".to_owned() }));
}

/// A project that the solution file no longer has is forgotten, so nothing that is said of it later comes back.
#[test]
fn replace_solution_when_a_project_is_gone_should_forget_it() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    let text = r#"<Solution><Folder Name="/src/"><Project Path="src/Sample.App/Sample.App.csproj" /></Folder></Solution>"#;
    let solution = SolutionFile::parse(Path::new("/solutions/SampleSolution.slnx"), text).expect("the text is a valid slnx file");

    // Act
    let added = session.replace_solution(solution);

    // Assert
    let is_known = session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Failed { message: "late".to_owned() });
    assert_eq!(added, Vec::<PathBuf>::new());
    assert_eq!((is_known, session.project_state(&library_path())), (false, None));
}

/// Returns the sample's session, with the library made from `inputs` beside its own file, and the app of which nobody knows it.
fn session_with_inputs(inputs: &[&str]) -> SolutionSession {
    let mut session = SolutionSession::new(sample_solution());
    let own = [library_path()].into_iter().chain(inputs.iter().map(|input| resolve_path(Path::new("/solutions"), input)));
    let input_files = Some(own.map(|path| path.to_string_lossy().into_owned()).collect());
    let library = EvaluatedProject { input_files, ..project_of(&[]) };
    session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Evaluated { project: Box::new(library) });
    let app = EvaluatedProject { input_files: None, ..project_of(&[]) };
    session.apply_project_outcome(&app_path(), ProjectEvaluationOutcome::Evaluated { project: Box::new(app) });
    session
}

/// Covers OUTSIDE-070: a project is made from its own file and from those that its last evaluation read; of one of which nobody knows them every file counts
/// that a build takes by its name, except those of the solution and its projects.
#[test]
fn projects_made_from_when_files_changed_should_name_the_projects_that_use_them() {
    let cases: [(&str, &str, &[PathBuf]); 7] = [
        ("its own file", "Sample.Library/Sample.Library.csproj", &[library_path()]),
        ("a file that it imports", "shared/versions.xml", &[library_path()]),
        ("a file for every project", "Directory.Build.props", &[app_path()]),
        ("the file of a project of which nothing is known", "src/Sample.App/Sample.App.csproj", &[app_path()]),
        ("the solution file", "SampleSolution.slnx", &[]),
        ("a file that is not read", "shared/other.xml", &[]),
        ("a source file", "Sample.Library/Order.cs", &[]),
    ];
    let session = session_with_inputs(&["shared/versions.xml"]);
    for (case, name, expected) in cases {
        let path = resolve_path(Path::new("/solutions"), name);
        for files in [ChangedFiles::new([path.clone()], []), ChangedFiles::new([], [path])] {
            // Act
            let projects = session.projects_made_from(&files);

            // Assert
            assert_eq!(projects, expected, "case: {case}");
        }
    }
}

/// Covers RENAME-037 and FILEOP-091: a file is found in the entries of a project, of what it imports and of what was evaluated, but not by a pattern alone. A
/// project file that makes no sense counts as naming it, other files that a project looks for do not.
#[test]
fn has_entry_for_when_projects_name_the_file_should_find_it() {
    let naming = r#"<Project><ItemGroup><Compile Update="Basket.cs" Link="Shown.cs" /></ItemGroup></Project>"#;
    let elsewhere = r#"<Project><ItemGroup><Compile Update="Models/Basket.cs" Link="Shown.cs" /></ItemGroup></Project>"#;
    let (sdk_style, listing) = (|| project_of(&[]), || EvaluatedProject { item_patterns: Vec::new(), ..project_of(&[]) });
    let cases = [
        ("by a pattern", "<Project />", None, Some(sdk_style()), false),
        ("in an entry", naming, None, Some(sdk_style()), true),
        ("of another folder", elsewhere, None, Some(sdk_style()), false),
        ("in what is imported", "<Project />", Some(naming), Some(sdk_style()), true),
        ("in what is not XML and only looked for", "<Project />", Some("<Basket.cs"), Some(sdk_style()), false),
        ("in a broken project", "<Project><Basket.cs", None, Some(sdk_style()), true),
        ("in the evaluation alone", "<Project />", None, Some(listing()), true),
        ("in a project that was not evaluated", naming, None, None, true),
        ("in none that was not evaluated", "<Project />", None, None, false),
    ];
    for (case, project_text, imported_text, evaluated, expected) in cases {
        // Arrange
        let folder = TempDir::new().expect("a folder can be made");
        let (project_path, imported, file) = (folder.path().join("Shop.csproj"), folder.path().join("shared.props"), folder.path().join("Basket.cs"));
        fs::write(&project_path, project_text).expect("the file can be written");
        if let Some(text) = imported_text {
            fs::write(&imported, text).expect("the file can be written");
        }
        let solution = SolutionFile::parse(&folder.path().join("Shop.slnx"), r#"<Solution><Project Path="Shop.csproj" /></Solution>"#);
        let mut session = SolutionSession::new(solution.expect("the solution is valid"));
        if let Some(evaluated) = evaluated {
            let item = ProjectItem { item_type: "Compile".to_owned(), path: file.to_string_lossy().into_owned(), link: None, dependent_upon: None };
            let input_files = Some([&project_path, &imported].map(|path| path.to_string_lossy().into_owned()).to_vec());
            let project = Box::new(EvaluatedProject { items: vec![item], input_files, ..evaluated });
            session.apply_project_outcome(&project_path, ProjectEvaluationOutcome::Evaluated { project });
        }

        // Act
        let is_named = session.has_entry_for(&file);

        // Assert
        assert_eq!(is_named, expected, "case: {case}");
    }
}

/// Covers OUTSIDE-072: a project that cannot be evaluated any more keeps its contents, its place and its key, is marked, and does not count as loaded. The next
/// evaluation that works takes that away.
#[test]
fn mark_unreadable_when_the_project_was_loaded_should_keep_its_contents() {
    // Arrange
    let mut session = loaded_session();
    let before = session.build_tree();
    let project = project_at(&session, &library_path()).expect("the library is loaded");

    // Act
    session.mark_unreadable(&library_path(), "broken".to_owned());

    // Assert
    let after = session.build_tree();
    let library = after.find(&NodeKey::of_project(&library_path())).expect("the tree has the library");
    let node = after.node(library).expect("the tree has the library");
    assert_eq!(session.project_state(&library_path()), Some(&ProjectState::Outdated { project: Arc::clone(&project), message: "broken".to_owned() }));
    assert_eq!((node.kind(), node.text()), (NodeKind::FailedProject, "Sample.Library (unloaded)"));
    assert_eq!(texts_under(&after, &library_path(), ""), texts_under(&before, &library_path(), ""));
    assert_eq!(after.node(after.root()).map(SolutionNode::text), Some("Solution 'SampleSolution' (1 of 2 projects)"));
    session.mark_unreadable(&library_path(), "still broken".to_owned());
    assert_eq!(session.project_state(&library_path()), Some(&ProjectState::Outdated { project: Arc::clone(&project), message: "still broken".to_owned() }));
    let evaluated = project_of(&[&library_path().with_file_name("Models/Customer.cs")]);
    session.apply_project_outcome(&library_path(), ProjectEvaluationOutcome::Evaluated { project: Box::new(evaluated) });
    assert_eq!(project_at(&session, &library_path()), Some(project));
}

/// Covers OUTSIDE-073 and AGENTS.md rule 25: whether the solution file was replaced since a clone was made can be told.
#[test]
fn has_solution_of_when_the_solution_file_was_replaced_should_return_false() {
    // Arrange
    let mut session = loaded_session();
    let earlier = session.clone();
    session.mark_unreadable(&library_path(), "broken".to_owned());
    let has_same_before = session.has_solution_of(&earlier);
    session.replace_solution(sample_solution());

    // Act
    let has_same = session.has_solution_of(&earlier);

    // Assert
    assert_eq!((has_same_before, has_same), (true, false));
}

/// Covers OUTSIDE-072: a project of which nothing was known has failed, and an unknown one changes nothing.
#[test]
fn mark_unreadable_when_nothing_was_known_should_have_no_contents() {
    // Arrange
    let mut session = SolutionSession::new(sample_solution());
    let before = session.clone();

    // Act
    session.mark_unreadable(Path::new("/elsewhere/Other.csproj"), "broken".to_owned());
    let after_unknown = session.clone();
    session.mark_unreadable(&library_path(), "broken".to_owned());

    // Assert
    assert_eq!(after_unknown, before);
    assert_eq!(session.project_state(&library_path()), Some(&ProjectState::Failed { message: "broken".to_owned() }));
    assert!(session.version() > before.version());
}
