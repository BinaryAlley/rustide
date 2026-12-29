//! Unit tests for file nesting.

use crate::{
    NodeId, NodeKind, SolutionTree,
    file_nesting::{NestingRules, nest_files},
    fixtures::SampleSolutionLoad,
};

/// Adds the files below `node_id` to `lines` in the order of `tree`, two spaces per file they nest under.
fn add_files(tree: &SolutionTree, node_id: NodeId, depth: usize, lines: &mut Vec<String>) {
    for child in tree.node(node_id).iter().flat_map(|node| node.children()) {
        let Some(node) = tree.node(*child) else { continue };
        if matches!(node.kind(), NodeKind::File(_)) {
            lines.push(format!("{}{}", "  ".repeat(depth), node.text()));
            add_files(tree, *child, depth + 1, lines);
        }
    }
}

/// Covers SENEST-001, SENEST-003 and SENEST-004: with Default, which a solution starts with, the kind of the project decides which files nest, each under the
/// longest matching base; a C# file never nests by its name.
#[test]
fn build_tree_when_names_share_a_base_should_nest_what_the_kind_of_the_project_nests_under_the_longest_matching_base() {
    // Arrange
    let files = [
        "appsettings.json",
        "appsettings.Development.json",
        "appsettings.Development.Local.json",
        "compose.yml",
        "compose.local.debug.yml",
        "compose.local.yml",
        "Customer.cs",
        "Customer.Validation.cs",
        "site.js",
        "site.ts",
    ];
    let json = ["appsettings.json", "  appsettings.Development.json", "    appsettings.Development.Local.json"];
    let yaml = ["compose.yml", "  compose.local.yml", "    compose.local.debug.yml"];
    let flat_yaml = ["compose.local.debug.yml", "compose.local.yml", "compose.yml"];
    let csharp = ["Customer.cs", "Customer.Validation.cs"];
    let web = [&json[..], &flat_yaml, &csharp, &["site.ts", "  site.js"]].concat();
    let library =
        [&["appsettings.Development.json", "appsettings.Development.Local.json", "appsettings.json"][..], &flat_yaml, &csharp, &["site.js", "site.ts"]];
    let cases = [
        ("Sample.App", &files[..], web),
        ("Sample.Library", &files, library.concat()),
        (SampleSolutionLoad::CONTAINER_PROJECT, &["compose.yml", "compose.local.debug.yml", "compose.local.yml"], yaml.to_vec()),
    ];

    for (project, project_files, expected) in cases {
        // Act
        let tree = SampleSolutionLoad::with_container_project().tree_with_files(project, project_files);

        // Assert
        let projects = tree.node(tree.root()).map_or(&[][..], |root| root.children());
        let project_node = projects.iter().find(|child| tree.node(**child).is_some_and(|node| node.text() == project)).expect("the project is in the tree");
        let mut lines = Vec::new();
        add_files(&tree, *project_node, 0, &mut lines);
        assert_eq!(lines, expected, "project: {project}");
    }
}

#[test]
fn nest_files_when_dependent_upon_is_given_should_nest_under_that_file() {
    // Arrange
    let files = [("Strings.resx", None), ("Strings.Designer.cs", Some("Strings.resx")), ("Form.cs", None), ("Form.Designer.cs", Some("..\\Form.CS"))];

    for rules in [NestingRules::Nothing, NestingRules::WebFiles, NestingRules::YamlFiles] {
        // Act
        let parents = nest_files(&files, rules);

        // Assert
        assert_eq!(parents, vec![None, Some(0), None, Some(2)], "rules: {rules:?}");
    }
}

#[test]
fn nest_files_when_dependent_upon_forms_a_cycle_should_show_those_files_directly() {
    // Arrange
    let files = [("a.txt", Some("b.txt")), ("b.txt", Some("a.txt")), ("c.txt", Some("c.txt")), ("d.txt", Some("missing.txt"))];

    // Act
    let parents = nest_files(&files, NestingRules::WebFiles);

    // Assert
    assert_eq!(parents, vec![None, None, None, None]);
}

#[test]
fn nest_files_when_folder_is_empty_should_return_nothing() {
    // Act
    let parents = nest_files(&[], NestingRules::WebFiles);

    // Assert
    assert_eq!(parents, []);
}
