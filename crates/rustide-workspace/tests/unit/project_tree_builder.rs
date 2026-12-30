//! Unit tests for building a project's part of the tree.

use std::path::{Path, PathBuf};

use rustide_host_protocol::{EvaluatedProject, PackageReference, ProjectItem};

use crate::{
    DependencyGroupKind, FileKind, NodeId, NodeKey, NodeKind, SolutionNode, SolutionTree, fixtures::project_of, project_tree_builder::add_project_contents,
};

/// Returns an item of `item_type` at `relative_path` under `project_folder`.
fn item(project_folder: &Path, item_type: &str, relative_path: &str) -> ProjectItem {
    ProjectItem { item_type: item_type.to_owned(), path: project_folder.join(relative_path).to_string_lossy().into_owned(), link: None, dependent_upon: None }
}

/// Returns the texts of `node_id`'s children.
fn child_texts(tree: &SolutionTree, node_id: NodeId) -> Vec<String> {
    tree.node(node_id).map_or_else(Vec::new, |node| node.children().iter().filter_map(|child| tree.node(*child)).map(|child| child.text().to_owned()).collect())
}

/// Returns the child of `node_id` whose text is `text`.
fn child_named(tree: &SolutionTree, node_id: NodeId, text: &str) -> NodeId {
    tree.node(node_id)
        .and_then(|node| node.children().iter().copied().find(|child| tree.node(*child).is_some_and(|child| child.text() == text)))
        .expect("the child exists")
}

/// Returns a tree holding one project node, and that node.
fn tree_with_project() -> (SolutionTree, NodeId) {
    let mut tree = SolutionTree::with_root(SolutionNode::new(NodeKey::new("solution"), NodeKind::Solution, "Solution".to_owned(), None), 1);
    let project = tree.add_child(tree.root(), NodeKey::new("project"), NodeKind::Project(crate::ProjectKind::Web), "Sample.App".to_owned(), None);
    (tree, project)
}

#[test]
fn add_project_contents_when_project_is_a_web_project_should_order_special_nodes_then_folders_then_files() {
    // Arrange
    let project_folder = PathBuf::from("/solution/Sample.App");
    let project = EvaluatedProject {
        is_web_project: true,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: Some("Properties".to_owned()),
        target_frameworks: vec!["net10.0".to_owned()],
        root_namespace: None,
        language_version: None,
        item_patterns: Vec::new(),
        items: vec![
            item(&project_folder, "None", "Properties/launchSettings.json"),
            item(&project_folder, "Content", "wwwroot/site.css"),
            item(&project_folder, "Compile", "Program.cs"),
            item(&project_folder, "Content", "appsettings.json"),
            item(&project_folder, "Content", "appsettings.Development.json"),
            item(&project_folder, "Compile", "services/CustomerService.cs"),
            item(&project_folder, "Compile", "Models/Customer.cs"),
            item(&project_folder, "Folder", "Empty/"),
        ],
        package_references: vec![
            PackageReference { name: "Zeta".to_owned(), version: None },
            PackageReference { name: "alpha".to_owned(), version: Some("1.0.0".to_owned()) },
        ],
        project_references: vec!["/solution/Sample.Library/Sample.Library.csproj".to_owned()],
        framework_references: vec!["Microsoft.AspNetCore.App".to_owned()],
        analyzers: Vec::new(),
        start_target: None,
        restore: None,
        input_files: None,
        assembly_name: None,
    };
    let (mut tree, project_node) = tree_with_project();

    // Act
    add_project_contents(&mut tree, project_node, &NodeKey::new("project"), &project_folder.join("Sample.App.csproj"), &project);

    // Assert
    assert_eq!(child_texts(&tree, project_node), ["Dependencies", "Properties", "wwwroot", "Empty", "Models", "services", "appsettings.json", "Program.cs"]);
    let dependencies = child_named(&tree, project_node, "Dependencies");
    assert_eq!(child_texts(&tree, dependencies), ["Frameworks", "Packages", "Projects"]);
    assert_eq!(child_texts(&tree, child_named(&tree, dependencies, "Packages")), ["alpha (1.0.0)", "Zeta"]);
    assert_eq!(child_texts(&tree, child_named(&tree, dependencies, "Projects")), ["Sample.Library"]);
    assert_eq!(child_texts(&tree, child_named(&tree, project_node, "appsettings.json")), ["appsettings.Development.json"]);
    assert_eq!(child_texts(&tree, child_named(&tree, project_node, "Properties")), ["launchSettings.json"]);
    let kinds: Vec<NodeKind> =
        ["Properties", "wwwroot", "Program.cs"].iter().filter_map(|text| tree.node(child_named(&tree, project_node, text)).map(SolutionNode::kind)).collect();
    assert_eq!(kinds, [NodeKind::PropertiesFolder, NodeKind::WebRootFolder, NodeKind::File(FileKind::CSharp)]);
    assert!(
        tree.node(child_named(&tree, dependencies, "Packages")).is_some_and(|node| node.kind() == NodeKind::DependencyGroup(DependencyGroupKind::Packages))
    );
}

#[test]
fn add_project_contents_when_items_are_linked_or_outside_should_place_them_by_link_or_name() {
    // Arrange
    let project_folder = PathBuf::from("/solution/Sample.Library");
    let mut linked = item(Path::new("/shared"), "Compile", "Shared.cs");
    linked.link = Some("Common\\Shared.cs".to_owned());
    let project = EvaluatedProject {
        is_web_project: false,
        is_test_project: false,
        is_sdk_style: false,
        properties_folder: None,
        target_frameworks: Vec::new(),
        root_namespace: None,
        language_version: None,
        item_patterns: Vec::new(),
        items: vec![
            linked,
            item(Path::new("/elsewhere"), "None", "Outside.txt"),
            item(&project_folder, "None", "Outside.TXT"),
            item(&project_folder, "None", "../escape/Up.txt"),
        ],
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore: None,
        input_files: None,
        assembly_name: None,
    };
    let (mut tree, project_node) = tree_with_project();

    // Act
    add_project_contents(&mut tree, project_node, &NodeKey::new("project"), &project_folder.join("Sample.Library.csproj"), &project);

    // Assert
    assert_eq!(child_texts(&tree, project_node), ["Common", "Outside.txt", "Up.txt"]);
    assert_eq!(child_texts(&tree, child_named(&tree, project_node, "Common")), ["Shared.cs"]);
}

#[test]
fn add_project_contents_when_items_have_the_same_name_should_keep_the_first_of_each_folder() {
    // Arrange
    let project_folder = PathBuf::from("/solution/Sample.Library");
    let names = ["Order.cs", "ORDER.cs", "Data/order.CS", "Data/Order.cs", "\u{c4}hre.cs", "\u{e4}hre.cs", "\u{c4}HRE.CS"];
    let project = EvaluatedProject { items: names.iter().map(|name| item(&project_folder, "Compile", name)).collect(), ..project_of(&[]) };
    let (mut tree, project_node) = tree_with_project();

    // Act
    add_project_contents(&mut tree, project_node, &NodeKey::new("project"), &project_folder.join("Sample.Library.csproj"), &project);

    // Assert
    let texts = child_texts(&tree, project_node);
    assert_eq!(texts, ["Dependencies", "Data", "Order.cs", "\u{c4}hre.cs", "\u{e4}hre.cs"], "only the letters A to Z are the same in both cases");
    assert_eq!(child_texts(&tree, child_named(&tree, project_node, "Data")), ["order.CS"]);
}

/// Covers SECTX-033: a project reference stands for the project file it refers to, and no other dependency for a file.
#[test]
fn add_project_contents_when_a_project_has_dependencies_should_give_only_project_references_a_path() {
    // Arrange
    let project_folder = PathBuf::from("/solution/Sample.App");
    let project = EvaluatedProject {
        package_references: vec![PackageReference { name: "Sample.Package".to_owned(), version: None }],
        project_references: vec!["/solution/Sample.App/../Sample.Library/Sample.Library.csproj".to_owned()],
        framework_references: vec!["Microsoft.NETCore.App".to_owned()],
        analyzers: vec!["/analyzers/Sample.Analyzer.dll".to_owned()],
        ..project_of(&[])
    };
    let (mut tree, project_node) = tree_with_project();

    // Act
    add_project_contents(&mut tree, project_node, &NodeKey::new("project"), &project_folder.join("Sample.App.csproj"), &project);

    // Assert
    let dependencies = child_named(&tree, project_node, "Dependencies");
    let path_of = |group: &str, name: &str| tree.node(child_named(&tree, child_named(&tree, dependencies, group), name)).and_then(SolutionNode::path).cloned();
    assert_eq!(path_of("Projects", "Sample.Library"), Some(PathBuf::from("/solution/Sample.Library/Sample.Library.csproj")));
    let others = [("Analyzers", "Sample.Analyzer"), ("Frameworks", "Microsoft.NETCore.App"), ("Packages", "Sample.Package")];
    assert_eq!(others.map(|(group, name)| path_of(group, name)), [None, None, None]);
}

/// Covers SENEST-005: the key of a file does not depend on the file that it nests under, so that what is selected and expanded stays when the nesting changes.
#[test]
fn add_project_contents_when_files_nest_should_give_each_the_key_of_its_folder_and_name() {
    // Arrange
    let project_folder = PathBuf::from("/solution/Sample.App");
    let names = ["appsettings.json", "appsettings.Development.json", "Data/seed.json", "Data/seed.Test.json", "Data/seed.Test.Local.json"];
    let project =
        EvaluatedProject { is_web_project: true, items: names.iter().map(|name| item(&project_folder, "Content", name)).collect(), ..project_of(&[]) };
    let (mut tree, project_node) = tree_with_project();

    // Act
    add_project_contents(&mut tree, project_node, &NodeKey::new("project"), &project_folder.join("Sample.App.csproj"), &project);

    // Assert
    for name in names {
        let found = tree.find(&NodeKey::new(format!("project/{name}"))).and_then(|node_id| tree.node(node_id)).map(SolutionNode::text);
        assert_eq!(found, name.rsplit('/').next(), "file: {name}");
    }
    let seed = child_named(&tree, child_named(&tree, project_node, "Data"), "seed.json");
    assert_eq!(child_texts(&tree, seed), ["seed.Test.json"], "the files are nested");
}

/// Covers SETREE-043: files outside the project's folder are linked, with and without a name for the link; its own files are not, whatever name they are given,
/// and neither are folders.
#[test]
fn add_project_contents_when_files_lie_outside_the_project_folder_should_mark_only_them_as_linked() {
    // Arrange
    let project_folder = PathBuf::from("/solution/Sample.Library");
    let mut named = item(Path::new("/solution/Shared"), "Compile", "Shared.cs");
    named.link = Some("Common/Renamed.cs".to_owned());
    let mut own = item(&project_folder, "Compile", "Own.cs");
    own.link = Some("Elsewhere.cs".to_owned());
    // The name of this folder begins like that of the project's.
    let neighbor = item(Path::new("/solution/Sample.Library.Tests"), "None", "Neighbor.txt");
    let project = EvaluatedProject { items: vec![named, own, neighbor], ..project_of(&[]) };
    let (mut tree, project_node) = tree_with_project();

    // Act
    add_project_contents(&mut tree, project_node, &NodeKey::new("project"), &project_folder.join("Sample.Library.csproj"), &project);

    // Assert
    let is_linked = |parent, text| tree.node(child_named(&tree, parent, text)).map(SolutionNode::is_linked);
    let common = child_named(&tree, project_node, "Common");
    assert_eq!([is_linked(common, "Renamed.cs"), is_linked(project_node, "Neighbor.txt")], [Some(true); 2]);
    assert_eq!([is_linked(project_node, "Elsewhere.cs"), is_linked(project_node, "Common")], [Some(false); 2]);
}

/// Covers SETREE-038, SETREE-028 and SETREE-029: folders, files and references are in the order of their characters, without regard to case and to hyphens at
/// the beginning.
#[test]
fn add_project_contents_when_names_have_digits_signs_and_hyphens_should_order_them_by_character() {
    // Arrange
    let project_folder = PathBuf::from("/solution/Sample.Library");
    let names = ["File2.txt", "-dashed.txt", "Beta.txt", "File10.txt", "_scored.txt", "alpha.txt", "File1.txt", ".dotted.txt"];
    let folders = ["part2/a.txt", "-pages/a.txt", "part10/a.txt"];
    let project = EvaluatedProject {
        is_web_project: false,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: None,
        target_frameworks: Vec::new(),
        root_namespace: None,
        language_version: None,
        item_patterns: Vec::new(),
        items: names.iter().chain(&folders).map(|name| item(&project_folder, "None", name)).collect(),
        package_references: ["Sample.Two", "-Sample.One"].map(|name| PackageReference { name: name.to_owned(), version: None }).to_vec(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore: None,
        input_files: None,
        assembly_name: None,
    };
    let (mut tree, project_node) = tree_with_project();

    // Act
    add_project_contents(&mut tree, project_node, &NodeKey::new("project"), &project_folder.join("Sample.Library.csproj"), &project);

    // Assert
    let expected_files = [".dotted.txt", "_scored.txt", "alpha.txt", "Beta.txt", "-dashed.txt", "File1.txt", "File10.txt", "File2.txt"];
    let expected: Vec<&str> = ["Dependencies", "-pages", "part10", "part2"].into_iter().chain(expected_files).collect();
    assert_eq!(child_texts(&tree, project_node), expected);
    let packages = child_named(&tree, child_named(&tree, project_node, "Dependencies"), "Packages");
    assert_eq!(child_texts(&tree, packages), ["-Sample.One", "Sample.Two"]);
}

#[test]
fn add_project_contents_when_dependencies_are_all_empty_should_show_an_empty_dependencies_node() {
    // Arrange
    let project = EvaluatedProject {
        is_web_project: false,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: Some("Properties".to_owned()),
        target_frameworks: Vec::new(),
        root_namespace: None,
        language_version: None,
        item_patterns: Vec::new(),
        items: Vec::new(),
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: vec!["/analyzers/Sample.Analyzer.dll".to_owned()],
        start_target: None,
        restore: None,
        input_files: None,
        assembly_name: None,
    };
    let (mut tree, project_node) = tree_with_project();

    // Act
    add_project_contents(&mut tree, project_node, &NodeKey::new("project"), Path::new("/solution/P/P.csproj"), &project);

    // Assert
    assert_eq!(child_texts(&tree, project_node), ["Dependencies"]);
    let dependencies = child_named(&tree, project_node, "Dependencies");
    assert_eq!(child_texts(&tree, child_named(&tree, dependencies, "Analyzers")), ["Sample.Analyzer"]);
}
