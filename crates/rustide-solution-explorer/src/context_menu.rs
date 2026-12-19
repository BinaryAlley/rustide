//! The context menu of each kind of node (SECTX-003 to SECTX-022).

use rustide_commands::{CommandId, MenuItem};
use rustide_workspace::{DependencyGroupKind, FileKind, NodeKind, ProjectKind};

use crate::explorer_commands::{BUILD_SOLUTION, command_id};

/// One row of a menu as written in the spec: a command, a disabled command, a submenu or a separator.
#[derive(Debug, Clone, Copy)]
enum Row {
    /// A command of the Solution Explorer, by identifier suffix.
    Run(&'static str),
    /// A command of another feature.
    RunOther(CommandId),
    /// A disabled command, by identifier suffix.
    Dimmed(&'static str),
    /// A submenu with this label; its rows are not observed yet.
    Submenu(&'static str),
    /// A separator.
    Line,
}

use Row::{Dimmed, Line, Run, RunOther, Submenu};

/// The rows every node that can have children offers after its first groups (SECTX-003, SECTX-005).
const COLLAPSE_GROUP: [Row; 3] = [Run("collapse-all-descendants"), Run("scope-to-this"), Run("new-view")];

/// Returns the context menu of a node of `kind`, whose expansion state is `is_expanded`, or an empty list for
/// nodes that have no menu.
pub(crate) fn context_menu(kind: NodeKind, is_expanded: bool) -> Vec<MenuItem> {
    let rows = match kind {
        NodeKind::Solution => solution_menu(),
        NodeKind::SolutionFolder => solution_folder_menu(),
        NodeKind::Project(project_kind) => project_menu(project_kind),
        NodeKind::FailedProject => project_menu(ProjectKind::CSharp),
        NodeKind::Dependencies => dependencies_menu(),
        NodeKind::DependencyGroup(DependencyGroupKind::Packages) => {
            [vec![Run("update-packages"), Run("manage-packages"), Line], COLLAPSE_GROUP.to_vec()].concat()
        }
        NodeKind::DependencyGroup(DependencyGroupKind::Projects) => {
            [vec![Run("add-project-reference"), Run("add-shared-project-reference"), Line], COLLAPSE_GROUP.to_vec(), vec![Line, Dimmed("paste")]].concat()
        }
        NodeKind::DependencyGroup(DependencyGroupKind::Analyzers | DependencyGroupKind::Frameworks) => COLLAPSE_GROUP.to_vec(),
        NodeKind::Dependency(_) => Vec::new(),
        NodeKind::PropertiesFolder | NodeKind::Folder => folder_menu(vec![Run("open")]),
        NodeKind::WebRootFolder => folder_menu(vec![Run("view-in-browser"), Run("browse-with")]),
        NodeKind::File(file_kind) => file_menu(file_kind),
    };
    rows.into_iter()
        .map(|row| match row {
            Run("collapse-all-descendants") if !is_expanded => MenuItem::DisabledCommand(command_id("collapse-all-descendants")),
            Run(suffix) => MenuItem::Command(command_id(suffix)),
            RunOther(id) => MenuItem::Command(id),
            Dimmed(suffix) => MenuItem::DisabledCommand(command_id(suffix)),
            Submenu(label) => MenuItem::Submenu { label, items: Vec::new() },
            Line => MenuItem::Separator,
        })
        .collect()
}

/// The solution's menu (SECTX-010).
fn solution_menu() -> Vec<Row> {
    vec![
        RunOther(BUILD_SOLUTION),
        Run("rebuild-solution"),
        Run("clean-solution"),
        Submenu("Analyze and Code Cleanup"),
        Run("batch-build"),
        Run("configuration-manager"),
        Run("manage-packages-for-solution"),
        Run("restore-packages"),
        Line,
        Run("run-tests"),
        Run("debug-tests"),
        Line,
        Run("collapse-all-descendants"),
        Run("new-view"),
        Submenu("File Nesting"),
        Line,
        Run("project-dependencies"),
        Run("project-build-order"),
        Line,
        Submenu("Add"),
        Run("sync-namespaces"),
        Line,
        Run("configure-startup-projects"),
        Line,
        Submenu("Git"),
        Line,
        Dimmed("paste"),
        Run("rename"),
        Line,
        Run("copy-full-path"),
        Run("open-folder-in-file-explorer"),
        Run("open-in-terminal"),
        Run("save-as-solution-filter"),
        Run("hide-unloaded-projects"),
        Line,
        Run("properties"),
    ]
}

/// A solution folder's menu (SECTX-011).
fn solution_folder_menu() -> Vec<Row> {
    [
        vec![Dimmed("build"), Dimmed("rebuild"), Line, Submenu("Add"), Line],
        COLLAPSE_GROUP.to_vec(),
        vec![
            Line,
            Run("cut"),
            Dimmed("paste"),
            Run("remove"),
            Run("rename"),
            Line,
            Dimmed("reload-project"),
            Dimmed("unload-project"),
            Run("hide-folder"),
            Dimmed("unhide-folders"),
            Line,
            Run("properties"),
        ],
    ]
    .concat()
}

/// A project's menu (SECTX-012 to SECTX-014).
fn project_menu(kind: ProjectKind) -> Vec<Row> {
    let is_web = kind == ProjectKind::Web;
    let mut first_group = vec![Run("build"), Run("rebuild"), Run("clean")];
    if matches!(kind, ProjectKind::Test | ProjectKind::Web) {
        first_group.push(Submenu("View"));
    }
    first_group.extend([Submenu("Analyze and Code Cleanup"), Run("pack"), Run("publish")]);
    let mut rows = [first_group, vec![Line, Run("run-tests"), Run("debug-tests"), Run("show-in-test-explorer"), Line]].concat();
    if is_web {
        rows.extend([Run("overview"), Line]);
    }
    rows.extend(COLLAPSE_GROUP);
    rows.extend([Submenu("File Nesting"), Line, Run("edit-project-file"), Line, Submenu("Build Dependencies"), Line, Submenu("Add"), Run("manage-packages")]);
    if is_web {
        rows.push(Run("manage-client-side-libraries"));
    }
    rows.extend([
        Run("manage-user-secrets"),
        Run("remove-unused-references"),
        Run("sync-namespaces"),
        Line,
        Run("configure-startup-projects"),
        Run("set-as-startup-project"),
        Submenu("Debug"),
        Line,
        Submenu("Git"),
        Line,
        Run("cut"),
        Dimmed("paste"),
        Run("remove"),
        Run("rename"),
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
    ]);
    rows
}

/// The Dependencies node's menu (SECTX-015).
fn dependencies_menu() -> Vec<Row> {
    [
        vec![
            Run("add-project-reference"),
            Run("add-shared-project-reference"),
            Run("add-com-reference"),
            Line,
            Run("manage-packages"),
            Run("remove-unused-references"),
            Line,
        ],
        COLLAPSE_GROUP.to_vec(),
        vec![Line, Dimmed("paste")],
    ]
    .concat()
}

/// A project folder's menu, starting with `first_rows` (SECTX-018, SECTX-019).
fn folder_menu(first_rows: Vec<Row>) -> Vec<Row> {
    [
        first_rows,
        vec![Line, Submenu("Add"), Line],
        COLLAPSE_GROUP.to_vec(),
        vec![
            Line,
            Submenu("Git"),
            Line,
            Run("exclude-from-project"),
            Line,
            Run("cut"),
            Run("copy"),
            Dimmed("paste"),
            Run("delete"),
            Run("rename"),
            Line,
            Run("copy-full-path"),
            Run("open-folder-in-file-explorer"),
            Run("open-in-terminal"),
            Line,
            Run("properties"),
        ],
    ]
    .concat()
}

/// A file's menu (SECTX-020 to SECTX-022): C# files offer the test group, YAML files the external tools group.
fn file_menu(kind: FileKind) -> Vec<Row> {
    let mut rows = vec![Run("open"), Run("open-with"), Line, Submenu("Code Cleanup"), Line];
    match kind {
        FileKind::CSharp => rows.extend([Run("run-tests"), Run("debug-tests"), Line]),
        FileKind::Yaml => rows.extend([Run("task-runner-explorer"), Run("configure-external-tools"), Line]),
        FileKind::Json | FileKind::Xml | FileKind::Image | FileKind::Razor | FileKind::Web | FileKind::Markdown | FileKind::Http | FileKind::Other => {}
    }
    rows.extend(COLLAPSE_GROUP);
    rows.extend([
        Line,
        Run("compare-with"),
        Line,
        Submenu("Git"),
        Line,
        Run("exclude-from-project"),
        Line,
        Run("cut"),
        Run("copy"),
        Run("delete"),
        Run("rename"),
        Line,
        Run("copy-full-path"),
        Run("open-containing-folder"),
        Line,
        Run("properties"),
    ]);
    rows
}

#[cfg(test)]
#[path = "../tests/unit/context_menu.rs"]
mod tests;
