//! Unit tests for the context menu of each kind of node (SECTX-003 to SECTX-022).

use std::collections::HashSet;

use rustide_commands::{CommandAvailability, CommandId, MenuItem};
use rustide_workspace::{DependencyGroupKind, FileKind, NodeKind, ProjectKind};

use crate::{
    context_menu::context_menu,
    explorer_commands::{COLLAPSE_ALL_DESCENDANTS, CONFIGURE_STARTUP_PROJECTS, PROPERTIES, command_id, explorer_commands},
    menu_facts::{MenuFacts, NodeOwner},
};

/// Every kind of node that has a menu.
fn kinds_with_menus() -> Vec<NodeKind> {
    vec![
        NodeKind::Solution,
        NodeKind::SolutionFolder,
        NodeKind::Project(ProjectKind::CSharp),
        NodeKind::Project(ProjectKind::Web),
        NodeKind::Project(ProjectKind::Test),
        NodeKind::Project(ProjectKind::Container),
        NodeKind::Project(ProjectKind::Other),
        NodeKind::FailedProject,
        NodeKind::Dependencies,
        NodeKind::DependencyGroup(DependencyGroupKind::Analyzers),
        NodeKind::DependencyGroup(DependencyGroupKind::Frameworks),
        NodeKind::DependencyGroup(DependencyGroupKind::Packages),
        NodeKind::DependencyGroup(DependencyGroupKind::Projects),
        NodeKind::Dependency(DependencyGroupKind::Packages),
        NodeKind::Dependency(DependencyGroupKind::Projects),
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
            MenuItem::CommandRow(row) => Some(row.command.as_str().trim_start_matches("solution-explorer.").to_owned()),
            MenuItem::Submenu { label, .. } | MenuItem::EmptySubmenu { label } => Some((*label).to_owned()),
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
    // Its command that restores the packages, for which there is a placeholder too (RESTORE-022).
    registered.insert(CommandId::new("packages.restore"));
    // The build feature's Configuration Manager command (BUILDCONFIG-030).
    registered.insert(CommandId::new("build.configuration-manager"));
    // The commands for the properties of a project and for the projects that start, for which there are placeholders too (PROJPROP-001, REFS-040).
    registered.extend([PROPERTIES, CONFIGURE_STARTUP_PROJECTS]);
    // The shell's command of File > New, which is the first row of the solution's Add submenu (FILEOP-200).
    registered.insert(CommandId::new("file.new-project"));

    for kind in kinds_with_menus() {
        // Act
        let items = context_menu(MenuFacts::new(kind, true));

        // Assert
        let ids = MenuItem::command_ids(&items);
        assert!(!ids.is_empty(), "case: {kind:?}");
        assert!(ids.iter().all(|id| registered.contains(id)), "case: {kind:?}, ids: {ids:?}");
        assert!(!matches!(items.first(), Some(MenuItem::Separator)) && !matches!(items.last(), Some(MenuItem::Separator)), "case: {kind:?}");
        assert!(items.windows(2).all(|pair| !matches!(pair, [MenuItem::Separator, MenuItem::Separator])), "case: {kind:?}");
    }
}

/// Covers SECTX-041: a file or folder that is not in the project can be included, and has nothing to collapse unless it is an open folder.
#[test]
fn context_menu_when_the_node_is_not_in_the_project_should_include_it() {
    for (kind, is_expanded, can_collapse) in
        [(NodeKind::Folder, true, true), (NodeKind::Folder, false, false), (NodeKind::File(FileKind::CSharp), false, false)]
    {
        // Act
        let names = row_names(&context_menu(MenuFacts { is_excluded: true, is_expanded, ..MenuFacts::new(kind, is_expanded) }));

        // Assert
        let has = ["include-in-project", "exclude-from-project", "collapse-all-descendants"].map(|name| names.iter().any(|own| own == name));
        assert_eq!(has, [true, false, can_collapse], "case: {kind:?}, expanded: {is_expanded}, rows: {names:?}");
    }
}

#[test]
fn context_menu_when_a_row_belongs_to_a_service_of_one_vendor_should_leave_it_out() {
    for kind in kinds_with_menus() {
        // Act
        let names = row_names(&context_menu(MenuFacts::new(kind, true)));

        // Assert
        assert!(!names.iter().any(|name| name == "modernize" || name == "configure-application-insights"), "SECTX-009, case: {kind:?}");
    }
}

/// Covers SECTX-033, SECTX-034 and SECTX-036.
#[test]
fn context_menu_when_node_is_a_dependency_should_have_a_menu_only_for_a_package_or_a_project() {
    // Arrange
    let cases = [
        (DependencyGroupKind::Analyzers, false),
        (DependencyGroupKind::Frameworks, false),
        (DependencyGroupKind::Packages, true),
        (DependencyGroupKind::Projects, true),
    ];

    for (group, has_menu) in cases {
        // Act
        let items = context_menu(MenuFacts::new(NodeKind::Dependency(group), false));

        // Assert
        assert_eq!(!items.is_empty(), has_menu, "case: {group:?}");
    }
}

/// Covers REFS-020 and question 9 of context-menus.md: what the menu of a reference to a project has.
#[test]
fn context_menu_when_node_is_a_reference_to_a_project_should_offer_remove() {
    // Act
    let items = context_menu(MenuFacts::new(NodeKind::Dependency(DependencyGroupKind::Projects), false));

    // Assert
    let expected =
        ["navigate-to-project", "remove", "view-in-object-browser", "scope-to-this", "new-view", "copy-full-path", "open-containing-folder", "properties"];
    assert_eq!(row_names(&items), expected);
    assert!(items.contains(&MenuItem::Command(command_id("remove"))));
}

/// Covers REFS-023: a package can be removed.
#[test]
fn context_menu_when_node_is_a_package_should_offer_remove() {
    // Act
    let items = context_menu(MenuFacts::new(NodeKind::Dependency(DependencyGroupKind::Packages), false));

    // Assert
    assert_eq!(row_names(&items), ["update-packages", "remove", "collapse-all-descendants", "scope-to-this", "new-view", "properties"]);
    assert!(items.contains(&MenuItem::Command(command_id("remove"))));
}

/// Covers REFS-023: only references can be removed so far, so Remove cannot be chosen for a project or a solution folder, and a project that is not loaded gets
/// no references.
#[test]
fn context_menu_when_nothing_can_be_removed_or_referenced_should_disable_the_rows() {
    // Arrange
    let kinds = [NodeKind::Project(ProjectKind::CSharp), NodeKind::FailedProject, NodeKind::SolutionFolder];

    // Act
    let menus = kinds.map(|kind| context_menu(MenuFacts::new(kind, false)));

    // Assert
    assert!(menus.iter().all(|items| items.contains(&MenuItem::DisabledCommand(command_id("remove")))), "{menus:?}");
    let can_reference = [NodeKind::Project(ProjectKind::CSharp), NodeKind::FailedProject]
        .map(|kind| add_rows(kind).unwrap_or_default().contains(&("Project Reference...".to_owned(), true)));
    assert_eq!(can_reference, [true, false]);
}

#[test]
fn context_menu_when_node_is_collapsed_should_disable_collapse_all_descendants() {
    // Act
    let collapsed = context_menu(MenuFacts::new(NodeKind::Folder, false));
    let expanded = context_menu(MenuFacts::new(NodeKind::Folder, true));

    // Assert
    assert!(collapsed.contains(&MenuItem::DisabledCommand(COLLAPSE_ALL_DESCENDANTS)));
    assert!(expanded.contains(&MenuItem::Command(COLLAPSE_ALL_DESCENDANTS)));
}

#[test]
fn context_menu_when_node_is_the_solution_should_start_with_build_and_end_with_properties() {
    // Act
    let names = row_names(&context_menu(MenuFacts::new(NodeKind::Solution, true)));

    // Assert
    assert_eq!(names.first().map(String::as_str), Some("build.build-solution"), "BUILD-005: the row runs the one command that builds the solution");
    assert_eq!(names.last().map(String::as_str), Some("properties"));
    assert!(!names.iter().any(|name| name == "scope-to-this"), "SECTX-005: the solution has no Scope to This");
    assert!(names.iter().any(|name| name == "new-view"));
}

/// Covers SECTX-013 and SECTX-014: the submenu View is for projects with the web SDK alone.
#[test]
fn context_menu_when_node_is_a_project_should_have_view_after_clean_only_for_the_web() {
    // Arrange
    let of_a_library = row_names(&context_menu(MenuFacts::new(NodeKind::Project(ProjectKind::CSharp), true)));
    let after_clean = of_a_library.iter().position(|name| name == "clean").map_or(0, |index| index + 1);
    let mut of_the_web = of_a_library.clone();
    of_the_web.insert(after_clean, "View".to_owned());

    for (kind, expected) in [(ProjectKind::Test, &of_a_library), (ProjectKind::Other, &of_a_library), (ProjectKind::Web, &of_the_web)] {
        // Act
        let names = row_names(&context_menu(MenuFacts::new(NodeKind::Project(kind), true)));

        // Assert
        assert_eq!(&names, expected, "case: {kind:?}");
    }
}

/// Covers SECTX-007, SECTX-020 and SECTX-038. Whether a C# file has the rows for tests depends on its project (SECTX-026), which the integration tests cover.
#[test]
fn context_menu_when_node_is_a_file_should_offer_delete_and_no_paste() {
    for kind in [FileKind::CSharp, FileKind::Yaml, FileKind::Json] {
        // Act
        let names = row_names(&context_menu(MenuFacts::new(NodeKind::File(kind), false)));

        // Assert
        assert!(names.iter().any(|name| name == "delete") && !names.iter().any(|name| name == "remove"), "SECTX-007, case: {kind:?}");
        assert!(!names.iter().any(|name| name == "paste"), "SECTX-020, case: {kind:?}");
        assert!(kind == FileKind::CSharp || !names.iter().any(|name| name == "run-tests"), "SECTX-038, case: {kind:?}");
    }
}

#[test]
fn context_menu_when_node_is_wwwroot_should_replace_open_with_browser_rows() {
    // Act
    let properties = row_names(&context_menu(MenuFacts::new(NodeKind::PropertiesFolder, false)));
    let web_root = row_names(&context_menu(MenuFacts::new(NodeKind::WebRootFolder, false)));

    // Assert
    assert_eq!(properties.first().map(String::as_str), Some("open"));
    assert_eq!(web_root.get(..2), Some(&["view-in-browser".to_owned(), "browse-with".to_owned()][..]));
    assert_eq!(web_root.get(2..), properties.get(1..), "SECTX-019");
    assert_ne!(command_id("view-in-browser").as_str(), "solution-explorer.unknown");
}

/// Returns the rows of the Add submenu of a node of `kind`, a separator as "-", and whether each can be chosen; `None` when the menu has no such submenu.
fn add_rows(kind: NodeKind) -> Option<Vec<(String, bool)>> {
    let commands = explorer_commands();
    let label_of = |id: &CommandId| match commands.iter().find(|command| command.id == *id) {
        Some(command) => command.label.to_owned(),
        // The command of File > New, which the shell brings.
        None if id.as_str() == "file.new-project" => "New Project...".to_owned(),
        None => String::new(),
    };
    let rows = context_menu(MenuFacts::new(kind, true)).into_iter().find_map(|item| match item {
        MenuItem::Submenu { label: "Add", items } => Some(items),
        MenuItem::Submenu { .. }
        | MenuItem::EmptySubmenu { .. }
        | MenuItem::Command(_)
        | MenuItem::DisabledCommand(_)
        | MenuItem::CommandRow(_)
        | MenuItem::Separator => None,
    })?;
    let row = |item: &MenuItem| match item {
        MenuItem::Command(id) => (label_of(id), true),
        MenuItem::DisabledCommand(id) => (label_of(id), false),
        MenuItem::CommandRow(row) => (label_of(&row.command), row.is_available),
        MenuItem::Submenu { label, .. } => ((*label).to_owned(), true),
        MenuItem::EmptySubmenu { label } => ((*label).to_owned(), false),
        MenuItem::Separator => ("-".to_owned(), false),
    };
    Some(rows.iter().map(row).collect())
}

/// Covers FILEOP-200 and FILEOP-007: a folder has the rows of a project without those of references. Rows whose feature does not exist yet are there as well,
/// drawn as not implemented (AGENTS.md rule 30).
#[test]
fn context_menu_when_node_takes_items_should_list_what_can_be_added() {
    // Arrange
    let items = ["New Item...", "Existing Item...", "Existing Item as Link...", "New Folder"];
    let references = ["-", "Project Reference...", "Shared Project Reference...", "COM Reference...", "-", "Service Reference..."];
    let others = ["-", "Class...", "-", "New EditorConfig"];
    let in_a_project = [&items[..], &references, &others].concat();
    let in_a_folder = [&items[..], &others].concat();
    let cases = [
        (NodeKind::Project(ProjectKind::CSharp), &in_a_project),
        (NodeKind::Project(ProjectKind::Web), &in_a_project),
        (NodeKind::Folder, &in_a_folder),
        (NodeKind::PropertiesFolder, &in_a_folder),
        (NodeKind::WebRootFolder, &in_a_folder),
    ];

    for (kind, labels) in cases {
        // Act
        let rows = add_rows(kind);

        // Assert
        let expected: Vec<(String, bool)> = labels.iter().map(|&label| (label.to_owned(), label != "-")).collect();
        assert_eq!(rows, Some(expected), "case: {kind:?}");
    }
}

/// Covers FILEOP-200: new solution items come with stage 8, so New Item..., which works elsewhere and therefore is not red, cannot be chosen here.
#[test]
fn context_menu_when_node_is_the_solution_or_a_solution_folder_should_list_what_can_be_added_there() {
    // Arrange
    let expected = [
        ("New Project...", true),
        ("Existing Project...", true),
        ("Existing Web Site...", true),
        ("-", false),
        ("New Item...", false),
        ("Existing Item...", true),
        ("New Solution Folder", true),
        ("-", false),
        ("New EditorConfig", true),
    ]
    .map(|(label, can_be_chosen)| (label.to_owned(), can_be_chosen));

    for kind in [NodeKind::Solution, NodeKind::SolutionFolder] {
        // Act
        let rows = add_rows(kind);

        // Assert
        assert_eq!(rows.as_deref(), Some(&expected[..]), "case: {kind:?}");
    }
}

/// Covers FILEOP-082 and NOTDONE-001: Rename of what the solution file names is a command that is not implemented, so its row is red; for the files and folders
/// of a project it works.
#[test]
fn context_menu_when_the_solution_file_names_the_node_should_have_the_rename_that_is_not_implemented() {
    // Arrange
    let of_solution = |kind| MenuFacts { owner: NodeOwner::Solution, ..MenuFacts::new(kind, true) };
    let cases = [
        (of_solution(NodeKind::Solution), "rename-in-solution"),
        (of_solution(NodeKind::SolutionFolder), "rename-in-solution"),
        (of_solution(NodeKind::File(FileKind::Yaml)), "rename-in-solution"),
        (MenuFacts::new(NodeKind::Project(ProjectKind::CSharp), true), "rename-in-solution"),
        (MenuFacts::new(NodeKind::Folder, true), "rename"),
        (MenuFacts::new(NodeKind::File(FileKind::CSharp), true), "rename"),
    ];
    let commands = explorer_commands();

    for (facts, expected) in cases {
        // Act
        let names = row_names(&context_menu(facts));

        // Assert
        let renaming: Vec<_> = names.iter().filter(|name| name.starts_with("rename")).collect();
        assert_eq!(renaming, [expected], "case: {facts:?}");
        let command = commands.iter().find(|command| command.id == command_id(expected)).expect("the command is there");
        assert_eq!((command.label, command.shortcut), ("Rename", Some("F2")), "case: {facts:?}");
        assert_eq!(command.availability == CommandAvailability::Available, expected == "rename", "case: {facts:?}");
    }
}

/// Covers SETREE-042: the row below a project that is not loaded stands for nothing that something could be done with.
#[test]
fn context_menu_when_the_node_repeats_the_text_of_a_project_should_be_empty() {
    // Act
    let items = context_menu(MenuFacts::new(NodeKind::UnloadedProjectText, false));

    // Assert
    assert!(items.is_empty(), "{items:?}");
}

/// Covers the edge case "The project is still loading or failed to load" and FILEOP-007.
#[test]
fn context_menu_when_node_takes_no_items_should_offer_no_new_item() {
    // Arrange
    let kinds = [NodeKind::FailedProject, NodeKind::File(FileKind::CSharp), NodeKind::Dependencies, NodeKind::DependencyGroup(DependencyGroupKind::Projects)];

    for kind in kinds {
        // Act
        let rows = add_rows(kind).unwrap_or_default();

        // Assert
        let can_add = rows.iter().any(|(label, can_be_chosen)| *can_be_chosen && (label == "New Item..." || label == "New Folder"));
        assert!(!can_add, "case: {kind:?}: {rows:?}");
    }
}

/// Covers NEWPROJ-002: the row does not begin a new solution, which would close the one whose menu it is.
#[test]
fn context_menu_when_it_can_add_to_the_solution_should_not_begin_a_new_one() {
    for kind in [NodeKind::Solution, NodeKind::SolutionFolder] {
        // Act
        let ids = MenuItem::command_ids(&context_menu(MenuFacts::new(kind, true)));

        // Assert
        assert!(ids.contains(&command_id("add-new-project")) && !ids.contains(&CommandId::new("file.new-project")), "case: {kind:?}: {ids:?}");
    }
}

/// Covers SECTX-061: the menu of a container project has nothing that is for C# projects only, though the solution has tests, and it opens the project file.
#[test]
fn context_menu_when_node_is_a_container_project_should_have_nothing_for_csharp_projects() {
    // Arrange
    let container = NodeKind::Project(ProjectKind::Container);
    let cases = [("loaded", NodeOwner::OlderProject), ("loading", NodeOwner::Project)];
    let expected = [
        "build",
        "rebuild",
        "clean",
        "collapse-all-descendants",
        "scope-to-this",
        "new-view",
        "edit-project-file",
        "Build Dependencies",
        "Add",
        "configure-startup-projects",
        "Git",
        "cut",
        "remove",
        "rename-in-solution",
        "unload-project",
        "load-direct-dependencies",
        "load-entire-dependency-tree",
        "copy-full-path",
        "open-folder-in-file-explorer",
        "open-in-terminal",
        "properties",
    ];

    for (case, owner) in cases {
        // Act
        let items = context_menu(MenuFacts { owner, has_tests: true, ..MenuFacts::new(container, true) });

        // Assert
        let names: Vec<String> = row_names(&items).into_iter().filter(|name| name != "paste").collect();
        assert_eq!(names, expected, "case: {case}");
        let added = MenuItem::command_ids(&items);
        let unwanted = ["add-project-reference", "add-class", "manage-packages", "set-as-startup-project", "run-tests"].map(command_id);
        assert!(!unwanted.iter().any(|id| added.contains(id)), "case: {case}");
    }
}
