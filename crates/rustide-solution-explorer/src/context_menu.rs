//! The context menu of each kind of node (SECTX-003 to SECTX-044).

use rustide_commands::{CommandId, MenuCommandRow, MenuItem};
use rustide_user_interface::RESTORE_PACKAGES;
use rustide_workspace::{DependencyGroupKind, FileKind, NodeKind, ProjectKind};

use crate::{
    explorer_commands::{BUILD_SOLUTION, command_id},
    menu_facts::{MenuFacts, NodeContents, NodeOwner},
    several_nodes::{CommonFacts, CommonKind, CommonRemoval},
};

/// One row of a menu as written in the spec: a command, a disabled command, a submenu or a separator.
#[derive(Debug, Clone, Copy)]
enum Row {
    /// A command of the Solution Explorer, by identifier suffix.
    Run(&'static str),
    /// A command of another feature.
    RunOther(CommandId),
    /// A command of the Solution Explorer, by identifier suffix, with a label of the row's own.
    RunLabeled(&'static str, &'static str),
    /// A disabled command, by identifier suffix.
    Dimmed(&'static str),
    /// A disabled command, by identifier suffix, with a label of the row's own.
    DimmedLabeled(&'static str, &'static str),
    /// A submenu with this label and these rows; none when they are not observed yet or come from a provider.
    Submenu(&'static str, &'static [Self]),
    /// A separator. One that is left without a row on one of its sides goes (SECTX-025).
    Line,
}

use Row::{Dimmed, DimmedLabeled, Line, Run, RunLabeled, RunOther, Submenu};

/// What can be added to the solution and to a solution folder (FILEOP-200). New Item... comes with the items of solution folders, until then it works elsewhere
/// only.
const ADD_TO_SOLUTION: Row = Submenu(
    "Add",
    &[
        Run("add-new-project"),
        Run("add-existing-project"),
        Run("add-existing-web-site"),
        Line,
        Dimmed("add-new-item"),
        Run("add-existing-item"),
        Run("add-solution-folder"),
        Line,
        Run("add-editor-config"),
    ],
);

/// What can be added to a project (FILEOP-200).
const ADD_TO_PROJECT: Row = Submenu(
    "Add",
    &[
        Run("add-new-item"),
        Run("add-existing-item"),
        Run("add-existing-item-as-link"),
        Run("add-new-folder"),
        Line,
        Run("add-project-reference"),
        Run("add-shared-project-reference"),
        Run("add-com-reference"),
        Line,
        Run("add-service-reference"),
        Line,
        Run("add-class"),
        Line,
        Run("add-editor-config"),
    ],
);

/// What can be added to a container project: no references and no classes (SECTX-061).
const ADD_TO_CONTAINER_PROJECT: Row =
    Submenu("Add", &[Run("add-new-item"), Run("add-existing-item"), Run("add-existing-item-as-link"), Run("add-new-folder"), Line, Run("add-editor-config")]);

/// What can be added to a folder of a project (FILEOP-200).
const ADD_TO_FOLDER: Row = Submenu(
    "Add",
    &[
        Run("add-new-item"),
        Run("add-existing-item"),
        Run("add-existing-item-as-link"),
        Run("add-new-folder"),
        Line,
        Run("add-class"),
        Line,
        Run("add-editor-config"),
    ],
);

/// What a menu of several folders has in the place of [`ADD_TO_FOLDER`]: the same rows, disabled, since something is added to one folder (FILEOP-141).
const ADD_TO_SEVERAL_FOLDERS: Row = Submenu(
    "Add",
    &[
        Dimmed("add-new-item"),
        Dimmed("add-existing-item"),
        Dimmed("add-existing-item-as-link"),
        Dimmed("add-new-folder"),
        Line,
        Dimmed("add-class"),
        Line,
        Dimmed("add-editor-config"),
    ],
);

/// The submenu that the providers fill (GITLINK-025).
const GIT: Row = Submenu("Git", &[]);

/// The rows every node that can have children offers after its first groups (SECTX-003, SECTX-005).
const COLLAPSE_GROUP: &[Row] = &[Run("collapse-all-descendants"), Run("scope-to-this"), Run("new-view")];

/// The rows of a node without children in place of [`COLLAPSE_GROUP`].
const SCOPE_GROUP: &[Row] = &[Run("scope-to-this"), Run("new-view")];

/// The submenu of a project for the order in which projects are built.
const BUILD_DEPENDENCIES: Row = Submenu("Build Dependencies", &[Run("project-dependencies"), Run("project-build-order")]);

/// The rows with which the menu of a project ends, after Paste (SECTX-012).
const PROJECT_END: &[Row] = &[
    Dimmed("remove"),
    Run("rename-in-solution"),
    Line,
    Run("unload-project"),
    Run("load-direct-dependencies"),
    Run("load-entire-dependency-tree"),
    Line,
    Run("copy-full-path"),
    Run("open-folder-in-file-explorer"),
    Run("open-in-terminal"),
    Line,
    Run("properties"),
];

/// The rows for tests (SECTX-026).
const TESTS: &[Row] = &[Run("run-tests"), Run("debug-tests")];

/// Returns the context menu of the node with `facts`, or an empty list for nodes that have no menu.
pub(crate) fn context_menu(facts: MenuFacts) -> Vec<MenuItem> {
    let rows = match facts.kind {
        NodeKind::Solution => solution_menu(facts),
        NodeKind::SolutionFolder => solution_folder_menu(facts),
        NodeKind::Project(ProjectKind::Container) => container_project_menu(facts),
        NodeKind::Project(project_kind) => project_menu(project_kind, facts),
        NodeKind::FailedProject => failed_project_menu(facts),
        NodeKind::UnloadedProject => [failed_project_menu(facts), vec![Line, Run("copy-full-path"), Run("open-folder-in-file-explorer")]].concat(),
        NodeKind::Dependencies => dependencies_menu(facts),
        NodeKind::DependencyGroup(DependencyGroupKind::Packages) => [&[Run("update-packages"), Run("manage-packages"), Line], COLLAPSE_GROUP].concat(),
        NodeKind::DependencyGroup(DependencyGroupKind::Projects) => {
            [&[Run("add-project-reference"), Run("add-shared-project-reference"), Line], COLLAPSE_GROUP, &[Line], paste_rows(facts)].concat()
        }
        NodeKind::DependencyGroup(DependencyGroupKind::Analyzers | DependencyGroupKind::Frameworks) => COLLAPSE_GROUP.to_vec(),
        NodeKind::Dependency(DependencyGroupKind::Packages) => {
            [&[Run("update-packages"), Line, Run("remove"), Line], COLLAPSE_GROUP, &[Line, Run("properties")]].concat()
        }
        NodeKind::Dependency(DependencyGroupKind::Projects) => project_reference_menu(),
        NodeKind::UnloadedProjectText | NodeKind::Dependency(DependencyGroupKind::Analyzers | DependencyGroupKind::Frameworks) => Vec::new(),
        NodeKind::PropertiesFolder => folder_menu(&[Run("open")], facts),
        NodeKind::WebRootFolder => folder_menu(&[Run("view-in-browser"), Run("browse-with")], facts),
        NodeKind::Folder => folder_menu(&[], facts),
        NodeKind::File(file_kind) => file_menu(file_kind, facts),
    };
    MenuItem::without_stray_separators(menu_items(&rows, facts.is_expanded))
}

/// Returns `rows` as the menu shows them for a node whose expansion state is `is_expanded`.
fn menu_items(rows: &[Row], is_expanded: bool) -> Vec<MenuItem> {
    rows.iter()
        .map(|row| match *row {
            Run("collapse-all-descendants") if !is_expanded => MenuItem::DisabledCommand(command_id("collapse-all-descendants")),
            Run(suffix) => MenuItem::Command(command_id(suffix)),
            RunOther(id) => MenuItem::Command(id),
            RunLabeled(suffix, label) => MenuItem::CommandRow(MenuCommandRow::new(command_id(suffix)).with_label(label)),
            Dimmed(suffix) => MenuItem::DisabledCommand(command_id(suffix)),
            DimmedLabeled(suffix, label) => {
                let labeled = MenuCommandRow::new(command_id(suffix)).with_label(label);
                MenuItem::CommandRow(MenuCommandRow { is_available: false, ..labeled })
            }
            Submenu(label, items) => MenuItem::Submenu { label, items: menu_items(items, is_expanded) },
            Line => MenuItem::Separator,
        })
        .collect()
}

/// Returns `rows` when they are there, and none otherwise.
const fn rows_if(are_there: bool, rows: &'static [Row]) -> &'static [Row] {
    if are_there { rows } else { &[] }
}

/// Returns the row of Paste, or none (SECTX-004): while there is nothing to paste, a project of the .NET SDK style and its folders do not have it, and in the
/// other menus it is disabled.
const fn paste_rows(facts: MenuFacts) -> &'static [Row] {
    let is_left_out = matches!(facts.owner, NodeOwner::Project)
        && matches!(facts.kind, NodeKind::Project(_) | NodeKind::Folder | NodeKind::PropertiesFolder | NodeKind::WebRootFolder);
    match (facts.can_paste, is_left_out) {
        (true, _) => &[Run("paste")],
        (false, true) => &[],
        (false, false) => &[Dimmed("paste")],
    }
}

/// The solution's menu (SECTX-010). Nothing can be hidden yet, so Unhide Folders is not there.
fn solution_menu(facts: MenuFacts) -> Vec<Row> {
    [
        &[
            RunOther(BUILD_SOLUTION),
            Run("rebuild-solution"),
            Run("clean-solution"),
            Submenu("Analyze and Code Cleanup", &[]),
            Run("batch-build"),
            RunOther(CommandId::new("build.configuration-manager")),
            Run("manage-packages-for-solution"),
            RunOther(RESTORE_PACKAGES),
            Line,
        ],
        rows_if(facts.has_tests, TESTS),
        &[Line, Run("collapse-all-descendants"), Run("new-view"), Submenu("File Nesting", &[Run("add-solution-file-nesting")]), Line],
        rows_if(facts.contents == NodeContents::FailedProject, &[Run("resolve-errors"), Line]),
        &[
            Run("project-dependencies"),
            Run("project-build-order"),
            Line,
            ADD_TO_SOLUTION,
            Run("sync-namespaces"),
            Line,
            Run("configure-startup-projects"),
            Line,
            GIT,
            Line,
        ],
        paste_rows(facts),
        &[Run("rename-in-solution"), Line, Run("copy-full-path"), Run("open-folder-in-file-explorer"), Run("open-in-terminal"), Run("save-as-solution-filter")],
        rows_if(facts.held.has_not_loaded, &[Run("load-all-projects")]),
        &[Run("hide-unloaded-projects"), Line, Run("properties")],
    ]
    .concat()
}

/// A solution folder's menu (SECTX-011, SECTX-029, SECTX-053).
fn solution_folder_menu(facts: MenuFacts) -> Vec<Row> {
    let holds_project = facts.contents == NodeContents::Project;
    let build: &[Row] = if holds_project { &[Run("build"), Run("rebuild")] } else { &[Dimmed("build"), Dimmed("rebuild")] };
    let reload: &[Row] = if facts.held.has_not_loaded { &[Run("reload-projects-in-solution-folder")] } else { &[Dimmed("reload-project")] };
    let unload: &[Row] = if facts.held.has_loaded { &[Run("unload-projects-in-solution-folder")] } else { &[Dimmed("unload-project")] };
    [
        build,
        &[Line, ADD_TO_SOLUTION, Line],
        COLLAPSE_GROUP,
        &[Line, Run("cut")],
        paste_rows(facts),
        &[Dimmed("remove"), Run("rename-in-solution"), Line],
        reload,
        unload,
        &[Run("hide-folder"), Dimmed("unhide-folders"), Line, Run("properties")],
    ]
    .concat()
}

/// The menu of a project that did not fail to load (SECTX-012 to SECTX-014), which has fewer rows when it is of the older format (SECTX-030).
fn project_menu(kind: ProjectKind, facts: MenuFacts) -> Vec<Row> {
    let is_newer = facts.owner != NodeOwner::OlderProject;
    let view: &[Row] = match kind {
        ProjectKind::Web => &[Submenu("View", &[Run("view-in-browser")])],
        ProjectKind::CSharp | ProjectKind::Test | ProjectKind::Container | ProjectKind::Other => &[],
    };
    [
        &[Run("build"), Run("rebuild"), Run("clean")],
        view,
        &[Submenu("Analyze and Code Cleanup", &[])],
        rows_if(is_newer, &[Run("pack"), Run("publish")]),
        &[Line],
        rows_if(facts.has_tests, &[Run("run-tests"), Run("debug-tests"), Run("show-in-test-explorer")]),
        &[Line],
        COLLAPSE_GROUP,
        rows_if(is_newer, &[Submenu("File Nesting", &[Run("add-project-file-nesting")]), Line, Run("edit-project-file")]),
        &[Line, BUILD_DEPENDENCIES, Line, ADD_TO_PROJECT, Run("manage-packages")],
        rows_if(is_newer, &[Run("manage-user-secrets"), Run("remove-unused-references"), Run("sync-namespaces")]),
        &[
            Line,
            Run("configure-startup-projects"),
            Run("set-as-startup-project"),
            Submenu("Debug", &[Run("start-new-instance"), Run("start-without-debugging"), Run("step-into-new-instance")]),
            Line,
            GIT,
            Line,
            Run("cut"),
        ],
        paste_rows(facts),
        PROJECT_END,
    ]
    .concat()
}

/// The menu of a container project that did not fail to load: that of another project without what is for C# projects only (SECTX-061).
fn container_project_menu(facts: MenuFacts) -> Vec<Row> {
    [
        &[Run("build"), Run("rebuild"), Run("clean"), Line],
        COLLAPSE_GROUP,
        &[Line, Run("edit-project-file"), Line, BUILD_DEPENDENCIES, Line, ADD_TO_CONTAINER_PROJECT, Line],
        &[Run("configure-startup-projects"), Line, GIT, Line, Run("cut")],
        paste_rows(facts),
        PROJECT_END,
    ]
    .concat()
}

/// The menu of a project that failed to load (SECTX-031), with which that of an unloaded one begins (SECTX-032).
fn failed_project_menu(facts: MenuFacts) -> Vec<Row> {
    [
        &[Run("reload-project"), Run("reload-project-with-dependencies"), Line],
        COLLAPSE_GROUP,
        // A project that failed to load has the row whatever its format, which is not known.
        &[Line, Run("edit-project-file"), Line, Run("cut")],
        paste_rows(facts),
        &[Dimmed("remove")],
    ]
    .concat()
}

/// The Dependencies node's menu (SECTX-015).
fn dependencies_menu(facts: MenuFacts) -> Vec<Row> {
    [
        &[
            Run("add-project-reference"),
            Run("add-shared-project-reference"),
            Run("add-com-reference"),
            Line,
            Run("manage-packages"),
            Run("remove-unused-references"),
            Line,
        ],
        COLLAPSE_GROUP,
        &[Line],
        paste_rows(facts),
    ]
    .concat()
}

/// The menu of a project reference (SECTX-033).
fn project_reference_menu() -> Vec<Row> {
    [
        &[Run("navigate-to-project"), Line, Run("remove"), Line, Run("view-in-object-browser"), Line],
        SCOPE_GROUP,
        &[Line, Run("copy-full-path"), Run("open-containing-folder"), Line, Run("properties")],
    ]
    .concat()
}

/// Returns the row that takes a file or folder out of its project, or brings it in when it is not in it (SECTX-041).
const fn membership_rows(is_excluded: bool) -> &'static [Row] {
    if is_excluded { &[Run("include-in-project")] } else { &[Run("exclude-from-project")] }
}

/// A project folder's menu, starting with `first_rows` (SECTX-018, SECTX-019, SECTX-037).
fn folder_menu(first_rows: &[Row], facts: MenuFacts) -> Vec<Row> {
    [
        first_rows,
        &[Line, ADD_TO_FOLDER, Line],
        // One that is not in the project has the row only while there is something to collapse.
        if facts.is_excluded && !facts.is_expanded { SCOPE_GROUP } else { COLLAPSE_GROUP },
        &[Line, GIT, Line],
        membership_rows(facts.is_excluded),
        &[Line, Run("cut"), Run("copy")],
        paste_rows(facts),
        &[Run("delete"), Run("rename"), Line, Run("copy-full-path"), Run("open-folder-in-file-explorer"), Run("open-in-terminal"), Line, Run("properties")],
    ]
    .concat()
}

/// A file's menu (SECTX-020 to SECTX-022, SECTX-038). One that is not in the folder of its project, or in no project, is removed instead of deleted (SECTX-039,
/// SECTX-040).
fn file_menu(kind: FileKind, facts: MenuFacts) -> Vec<Row> {
    let is_own = matches!(facts.owner, NodeOwner::Project | NodeOwner::OlderProject);
    let can_have_children = (kind == FileKind::CSharp && !facts.is_excluded) || facts.contents == NodeContents::NestedFiles;
    let collapse: &[Row] = if can_have_children { COLLAPSE_GROUP } else { SCOPE_GROUP };
    let removal: &[Row] = if is_own { &[Run("delete")] } else { &[Run("remove")] };
    // A file of a solution folder is named by the solution file (FILEOP-082).
    let renaming: &[Row] = match facts.owner {
        NodeOwner::Project | NodeOwner::OlderProject => &[Run("rename")],
        NodeOwner::Solution => &[Run("rename-in-solution")],
        NodeOwner::Link => &[],
    };
    [
        &[Run("open"), Run("open-with"), Line, Submenu("Code Cleanup", &[]), Line],
        rows_if(facts.has_tests, TESTS),
        &[Line],
        collapse,
        &[Line, Run("compare-with"), Line, GIT, Line],
        rows_if(is_own, membership_rows(facts.is_excluded)),
        &[Line, Run("cut"), Run("copy")],
        removal,
        renaming,
        &[Line, Run("copy-full-path"), Run("open-containing-folder"), Line, Run("properties")],
    ]
    .concat()
}

/// Returns the context menu of several selected nodes, which has what all of them have in common (SECTX-023, SECTX-024, SECTX-042, SECTX-043, SECTX-046).
pub(crate) fn menu_of_several(common: CommonFacts) -> Vec<MenuItem> {
    let removal: &[Row] = match common.removal {
        CommonRemoval::Delete => &[Run("delete")],
        // Several links can be removed, but not yet several files of the solution.
        CommonRemoval::Remove => &[Run("remove")],
        CommonRemoval::Mixed => &[Dimmed("delete")],
    };
    let exclusion = rows_if(common.can_all_be_excluded || common.can_all_be_included, membership_rows(common.can_all_be_included));
    // The tests of one project or file can be run, but not yet those of several.
    let tests = rows_if(common.has_tests, &[Dimmed("run-tests"), Dimmed("debug-tests")]);
    let rows = match common.kind {
        CommonKind::Files => files_menu(common, tests, exclusion, removal),
        CommonKind::Folders => folders_menu(exclusion, removal),
        CommonKind::FilesAndFolders => [
            tests,
            &[Line, Dimmed("compare-with"), Line, GIT, Line],
            exclusion,
            &[Line, Run("cut"), Run("copy")],
            removal,
            &[Line, Run("copy-full-path"), Run("open-containing-folder"), Line, Run("properties")],
        ]
        .concat(),
        CommonKind::Projects => projects_menu(),
        CommonKind::FailedProjects => {
            vec![Run("reload-project"), Run("reload-project-with-dependencies"), Line, Run("cut"), Dimmed("paste"), Dimmed("remove")]
        }
        CommonKind::UnloadedProjects => vec![
            DimmedLabeled("build", "Build Selection"),
            DimmedLabeled("rebuild", "Rebuild Selection"),
            DimmedLabeled("clean", "Clean Selection"),
            Line,
            Dimmed("cut"),
            Dimmed("copy"),
            Dimmed("remove"),
            Line,
            Run("configure-startup-projects"),
            Line,
            Run("reload-project"),
            Run("reload-project-with-dependencies"),
        ],
        CommonKind::SolutionFolders => vec![Run("cut"), Dimmed("paste"), Dimmed("remove"), Line, Run("properties")],
        CommonKind::References => vec![Dimmed("remove"), Line, Run("properties")],
        CommonKind::Changeable => vec![GIT, Line, Run("properties")],
        CommonKind::WithProperties => vec![Run("properties")],
        CommonKind::Different => Vec::new(),
    };
    MenuItem::without_stray_separators(menu_items(&rows, false))
}

/// The menu of several files (SECTX-023), with the rows for `tests`, for the `exclusion` from their project and for their `removal`.
fn files_menu(common: CommonFacts, tests: &[Row], exclusion: &[Row], removal: &[Row]) -> Vec<Row> {
    let comparison: &[Row] = if common.are_two { &[Run("compare-selected")] } else { &[Dimmed("compare-selected")] };
    [
        &[Run("open"), Run("open-with"), Line, Submenu("Code Cleanup", &[]), Line],
        tests,
        &[Line, Dimmed("collapse-all-descendants"), Dimmed("new-view"), Line],
        comparison,
        &[Line, GIT, Line],
        exclusion,
        &[Line, Run("cut"), Run("copy")],
        removal,
        &[Dimmed("rename"), Line, Run("copy-full-path"), Run("open-containing-folder"), Line, Run("properties")],
    ]
    .concat()
}

/// The menu of several folders of projects (SECTX-043), with the rows for the `exclusion` from their project and for their `removal`.
fn folders_menu(exclusion: &[Row], removal: &[Row]) -> Vec<Row> {
    [
        &[ADD_TO_SEVERAL_FOLDERS, Line, Dimmed("collapse-all-descendants"), Dimmed("new-view"), Line, GIT, Line],
        exclusion,
        &[Line, Run("cut"), Run("copy")],
        removal,
        &[Dimmed("rename"), Line, Run("copy-full-path"), Run("open-folder-in-file-explorer"), Line, Run("properties")],
    ]
    .concat()
}

/// The menu of several projects (SECTX-042).
fn projects_menu() -> Vec<Row> {
    vec![
        RunLabeled("build", "Build Selection"),
        RunLabeled("rebuild", "Rebuild Selection"),
        RunLabeled("clean", "Clean Selection"),
        Line,
        Run("project-dependencies"),
        Run("project-build-order"),
        Line,
        GIT,
        Line,
        Dimmed("cut"),
        Dimmed("copy"),
        Dimmed("remove"),
        Line,
        Run("configure-startup-projects"),
        Line,
        Run("unload-project"),
        Run("load-direct-dependencies"),
        Run("load-entire-dependency-tree"),
        Line,
        Run("properties"),
    ]
}

#[cfg(test)]
#[path = "../tests/unit/context_menu.rs"]
mod tests;
