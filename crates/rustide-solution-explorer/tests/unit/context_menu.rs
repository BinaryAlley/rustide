//! Unit tests for the context menu of each kind of node (SECTX-003 to SECTX-022).

use std::collections::HashSet;

use rustide_commands::{CommandId, MenuItem};
use rustide_workspace::{DependencyGroupKind, FileKind, NodeKind, ProjectKind};

use crate::{
    context_menu::context_menu,
    explorer_commands::{COLLAPSE_ALL_DESCENDANTS, command_id, explorer_commands},
};

/// Every kind of node that has a menu.
fn kinds_with_menus() -> Vec<NodeKind> {
    vec![
        NodeKind::Solution,
        NodeKind::SolutionFolder,
        NodeKind::Project(ProjectKind::CSharp),
        NodeKind::Project(ProjectKind::Web),
        NodeKind::Project(ProjectKind::Test),
        NodeKind::Project(ProjectKind::Other),
        NodeKind::FailedProject,
        NodeKind::Dependencies,
        NodeKind::DependencyGroup(DependencyGroupKind::Analyzers),
        NodeKind::DependencyGroup(DependencyGroupKind::Frameworks),
        NodeKind::DependencyGroup(DependencyGroupKind::Packages),
        NodeKind::DependencyGroup(DependencyGroupKind::Projects),
        NodeKind::PropertiesFolder,
        NodeKind::WebRootFolder,
        NodeKind::Folder,
        NodeKind::File(FileKind::CSharp),
        NodeKind::File(FileKind::Yaml),
        NodeKind::File(FileKind::Json),
    ]
}

/// Returns the labels of the rows that are not separators, by command suffix or submenu label.
fn row_names(items: &[MenuItem]) -> Vec<String> {
    items
        .iter()
        .filter_map(|item| match item {
            MenuItem::Command(id) | MenuItem::DisabledCommand(id) => Some(id.as_str().trim_start_matches("solution-explorer.").to_owned()),
            MenuItem::Submenu { label, .. } => Some((*label).to_owned()),
            MenuItem::Separator => None,
        })
        .collect()
}

#[test]
fn context_menu_when_node_has_a_menu_should_only_use_registered_commands() {
    // Arrange
    let mut registered: HashSet<_> = explorer_commands().into_iter().map(|command| command.id).collect();
    // The build feature's command, for which the Solution Explorer registers a placeholder (BUILD-005).
    registered.insert(CommandId::new("build.build-solution"));

    for kind in kinds_with_menus() {
        // Act
        let items = context_menu(kind, true);

        // Assert
        let ids = MenuItem::command_ids(&items);
        assert!(!ids.is_empty(), "case: {kind:?}");
        assert!(ids.iter().all(|id| registered.contains(id)), "case: {kind:?}, ids: {ids:?}");
        assert!(!matches!(items.first(), Some(MenuItem::Separator)) && !matches!(items.last(), Some(MenuItem::Separator)), "case: {kind:?}");
        assert!(items.windows(2).all(|pair| !matches!(pair, [MenuItem::Separator, MenuItem::Separator])), "case: {kind:?}");
    }
}

#[test]
fn context_menu_when_a_row_belongs_to_a_service_of_one_vendor_should_leave_it_out() {
    for kind in kinds_with_menus() {
        // Act
        let names = row_names(&context_menu(kind, true));

        // Assert
        assert!(!names.iter().any(|name| name == "modernize" || name == "configure-application-insights"), "SECTX-009, case: {kind:?}");
    }
}

#[test]
fn context_menu_when_node_is_a_dependency_should_have_no_menu() {
    // Act
    let items = context_menu(NodeKind::Dependency(DependencyGroupKind::Packages), false);

    // Assert
    assert_eq!(items, []);
}

#[test]
fn context_menu_when_node_is_collapsed_should_disable_collapse_all_descendants() {
    // Act
    let collapsed = context_menu(NodeKind::Folder, false);
    let expanded = context_menu(NodeKind::Folder, true);

    // Assert
    assert!(collapsed.contains(&MenuItem::DisabledCommand(COLLAPSE_ALL_DESCENDANTS)));
    assert!(expanded.contains(&MenuItem::Command(COLLAPSE_ALL_DESCENDANTS)));
}

#[test]
fn context_menu_when_node_is_the_solution_should_start_with_build_and_end_with_properties() {
    // Act
    let names = row_names(&context_menu(NodeKind::Solution, true));

    // Assert
    assert_eq!(names.first().map(String::as_str), Some("build.build-solution"), "BUILD-005: the row runs the one command that builds the solution");
    assert_eq!(names.last().map(String::as_str), Some("properties"));
    assert!(!names.iter().any(|name| name == "scope-to-this"), "SECTX-005: the solution has no Scope to This");
    assert!(names.iter().any(|name| name == "new-view"));
}

#[test]
fn context_menu_when_project_is_a_web_or_test_project_should_add_their_rows() {
    // Act
    let library = row_names(&context_menu(NodeKind::Project(ProjectKind::CSharp), true));
    let test = row_names(&context_menu(NodeKind::Project(ProjectKind::Test), true));
    let web = row_names(&context_menu(NodeKind::Project(ProjectKind::Web), true));

    // Assert
    assert_eq!(test.len(), library.len() + 1, "SECTX-013");
    assert_eq!(test.iter().position(|name| name == "View"), test.iter().position(|name| name == "clean").map(|index| index + 1));
    for added in ["View", "overview", "manage-client-side-libraries"] {
        assert!(web.iter().any(|name| name == added) && !library.iter().any(|name| name == added), "SECTX-014: {added}");
    }
}

#[test]
fn context_menu_when_node_is_a_file_should_offer_delete_and_no_paste() {
    // Arrange
    let cases = [(FileKind::CSharp, true), (FileKind::Yaml, false), (FileKind::Json, false)];

    for (kind, has_tests) in cases {
        // Act
        let names = row_names(&context_menu(NodeKind::File(kind), false));

        // Assert
        assert!(names.iter().any(|name| name == "delete") && !names.iter().any(|name| name == "remove"), "SECTX-007, case: {kind:?}");
        assert!(!names.iter().any(|name| name == "paste"), "SECTX-020, case: {kind:?}");
        assert_eq!(names.iter().any(|name| name == "run-tests"), has_tests, "SECTX-021, case: {kind:?}");
    }
}

#[test]
fn context_menu_when_node_is_wwwroot_should_replace_open_with_browser_rows() {
    // Act
    let properties = row_names(&context_menu(NodeKind::PropertiesFolder, false));
    let web_root = row_names(&context_menu(NodeKind::WebRootFolder, false));

    // Assert
    assert_eq!(properties.first().map(String::as_str), Some("open"));
    assert_eq!(web_root.get(..2), Some(&["view-in-browser".to_owned(), "browse-with".to_owned()][..]));
    assert_eq!(web_root.get(2..), properties.get(1..), "SECTX-019");
    assert_ne!(command_id("view-in-browser").as_str(), "solution-explorer.unknown");
}
