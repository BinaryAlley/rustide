//! The rows of the context menus that unload projects and load them again (specs/solution-explorer/context-menus.md, SECTX-010 and SECTX-048 to SECTX-060).

use std::{path::PathBuf, rc::Rc};

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, PermissionNeed};
use rustide_user_interface::{CommandDispatcher, OPEN_SOLUTIONS, ProjectLoading, change_loaded_projects};
use rustide_workspace::{NodeKind, SolutionNode};

use crate::{
    SolutionExplorer,
    explorer_commands::{OPTIONAL_NODE_PARAMETERS, OPTIONAL_NODES_PARAMETERS},
    menu_facts::projects_in,
    solution_explorer::{no_selection, no_solution},
};

/// A project's menu: Unload Project (SECTX-056).
const UNLOAD_PROJECT: CommandId = CommandId::new("solution-explorer.unload-project");
/// The menu of a project that is not loaded: Reload Project (SECTX-050).
const RELOAD_PROJECT: CommandId = CommandId::new("solution-explorer.reload-project");
/// The menu of a project that is not loaded: Reload Project with Dependencies (SECTX-051).
const RELOAD_WITH_DEPENDENCIES: CommandId = CommandId::new("solution-explorer.reload-project-with-dependencies");
/// A project's menu: Load Direct Dependencies (SECTX-051).
const LOAD_DIRECT_DEPENDENCIES: CommandId = CommandId::new("solution-explorer.load-direct-dependencies");
/// A solution folder's menu: Unload Projects in Solution Folder (SECTX-053).
const UNLOAD_IN_FOLDER: CommandId = CommandId::new("solution-explorer.unload-projects-in-solution-folder");
/// A solution folder's menu: Reload Projects in Solution Folder (SECTX-053).
const RELOAD_IN_FOLDER: CommandId = CommandId::new("solution-explorer.reload-projects-in-solution-folder");
/// The solution's menu: Load All Projects (SECTX-010).
const LOAD_ALL_PROJECTS: CommandId = CommandId::new("solution-explorer.load-all-projects");
/// The solution's menu: Resolve Errors (SECTX-010).
const RESOLVE_ERRORS: CommandId = CommandId::new("solution-explorer.resolve-errors");

/// What an agent needs for all of them: loading a project runs what its build files say (SECTX-060).
const OPENS_SOLUTIONS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&OPEN_SOLUTIONS)]);

/// Finds the files of the projects that a row acts on, or tells why there are none.
type ProjectFinding = fn(&SolutionExplorer, &CommandArguments, &App) -> Result<Vec<PathBuf>, String>;

/// A row that unloads or loads projects.
struct LoadingCommand {
    /// The command of the row.
    command: Command,
    /// What happens to the projects.
    loading: ProjectLoading,
    /// Which projects they are.
    find: ProjectFinding,
}

/// The rows.
const LOADING: [LoadingCommand; 8] = [
    LoadingCommand {
        command: Command::new(UNLOAD_PROJECT, "Unload Project").with_parameters(OPTIONAL_NODES_PARAMETERS),
        loading: ProjectLoading::Unload,
        find: |explorer, arguments, _| projects_of_nodes(explorer, arguments, |kind| kind != NodeKind::UnloadedProject, "is unloaded already"),
    },
    LoadingCommand {
        command: Command::new(RELOAD_PROJECT, "Reload Project").with_parameters(OPTIONAL_NODES_PARAMETERS),
        loading: ProjectLoading::Load,
        find: |explorer, arguments, _| projects_of_nodes(explorer, arguments, is_not_loaded, "is loaded already"),
    },
    LoadingCommand {
        command: Command::new(RELOAD_WITH_DEPENDENCIES, "Reload Project with Dependencies").with_parameters(OPTIONAL_NODES_PARAMETERS),
        loading: ProjectLoading::LoadWithDependencies,
        find: |explorer, arguments, _| projects_of_nodes(explorer, arguments, is_not_loaded, "is loaded already"),
    },
    LoadingCommand {
        command: Command::new(LOAD_DIRECT_DEPENDENCIES, "Load Direct Dependencies").with_parameters(OPTIONAL_NODES_PARAMETERS),
        loading: ProjectLoading::Load,
        find: direct_dependencies,
    },
    LoadingCommand {
        command: Command::new(UNLOAD_IN_FOLDER, "Unload Projects in Solution Folder").with_parameters(OPTIONAL_NODE_PARAMETERS),
        loading: ProjectLoading::Unload,
        find: |explorer, arguments, _| projects_of_folder(explorer, arguments, |kind| matches!(kind, NodeKind::Project(_)), "that could be unloaded"),
    },
    LoadingCommand {
        command: Command::new(RELOAD_IN_FOLDER, "Reload Projects in Solution Folder").with_parameters(OPTIONAL_NODE_PARAMETERS),
        loading: ProjectLoading::Load,
        find: |explorer, arguments, _| projects_of_folder(explorer, arguments, is_not_loaded, "that is not loaded"),
    },
    LoadingCommand {
        command: Command::new(LOAD_ALL_PROJECTS, "Load All Projects"),
        loading: ProjectLoading::Load,
        find: |explorer, _, _| projects_of_solution(explorer, is_not_loaded, "Every project is loaded already."),
    },
    LoadingCommand {
        command: Command::new(RESOLVE_ERRORS, "Resolve Errors"),
        loading: ProjectLoading::Load,
        find: |explorer, _, _| projects_of_solution(explorer, |kind| kind == NodeKind::FailedProject, "No project has failed to load."),
    },
];

/// Returns the commands of the rows.
pub(crate) fn loading_commands() -> [Command; 8] {
    LOADING.map(|row| row.command.with_agent_access(OPENS_SOLUTIONS))
}

/// Registers `command`, acting on `explorer`, when it is one of the rows here. Returns `None` when it is not.
pub(crate) fn register_loading(command: &Command, explorer: &Entity<SolutionExplorer>, app: &mut App) -> Option<Result<(), CommandError>> {
    let LoadingCommand { loading, find, .. } = LOADING.into_iter().find(|row| row.command.id == command.id)?;
    let acting = explorer.clone();
    let run = move |arguments: &CommandArguments, run_app: &mut App| {
        let shown = acting.read(run_app);
        let projects = find(shown, arguments, run_app)?;
        let solution = shown.solution.clone();
        change_loaded_projects(&solution, projects, loading, run_app)
    };
    Some(CommandDispatcher::register(app, command.clone(), Some(Rc::new(run))))
}

/// Returns whether a project whose row is of the kind `kind` is not loaded: the user has unloaded it, or it could not be loaded.
fn is_not_loaded(kind: NodeKind) -> bool {
    matches!(kind, NodeKind::UnloadedProject | NodeKind::FailedProject)
}

/// Returns the files of the projects among `nodes` whose kind `is_wanted`.
fn paths_of<'tree>(nodes: impl IntoIterator<Item = &'tree SolutionNode>, is_wanted: fn(NodeKind) -> bool) -> Vec<PathBuf> {
    nodes.into_iter().filter(|node| is_wanted(node.kind())).filter_map(|node| node.path().cloned()).collect()
}

/// Returns the files of the projects whose nodes `arguments` name, or else of the selected ones, whose kind `is_wanted`. Of several the others are left out
/// (SECTX-054).
///
/// # Errors
///
/// Returns that a node is no project, or that none is wanted, which `otherwise` says of the first one.
fn projects_of_nodes(
    explorer: &SolutionExplorer,
    arguments: &CommandArguments,
    is_wanted: fn(NodeKind) -> bool,
    otherwise: &str,
) -> Result<Vec<PathBuf>, String> {
    let tree = explorer.shown_tree().ok_or_else(no_solution)?;
    let node_ids = explorer.nodes_or_selected(arguments)?;
    let nodes: Vec<&SolutionNode> = node_ids.into_iter().filter_map(|node_id| tree.node(node_id)).collect();
    let is_project = |node: &&&SolutionNode| matches!(node.kind(), NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject);
    if let Some(other) = nodes.iter().find(|node| !is_project(node)) {
        return Err(format!("{} is not a project", other.text()));
    }
    let projects = paths_of(nodes.iter().copied(), is_wanted);
    match nodes.first() {
        None => Err(no_selection()),
        Some(first) if projects.is_empty() => Err(format!("{} {otherwise}.", first.path().and_then(|path| path.file_stem()).unwrap_or_default().display())),
        Some(_) => Ok(projects),
    }
}

/// Returns the files of the projects in the solution folder whose node `arguments` name, or else the selected one, whose kind `is_wanted`, at any depth
/// (SECTX-053).
///
/// # Errors
///
/// Returns that the node is no solution folder, or that it has no such project, which `wanted` describes.
fn projects_of_folder(
    explorer: &SolutionExplorer,
    arguments: &CommandArguments,
    is_wanted: fn(NodeKind) -> bool,
    wanted: &str,
) -> Result<Vec<PathBuf>, String> {
    let tree = explorer.shown_tree().ok_or_else(no_solution)?;
    let node_id = match arguments.get("node") {
        Some(key) => explorer.find_node(key)?,
        None => tree.only_selected()?,
    };
    let node = tree.node(node_id).ok_or_else(no_selection)?;
    if node.kind() != NodeKind::SolutionFolder {
        return Err(format!("{} is not a solution folder", node.text()));
    }
    let projects = paths_of(projects_in(tree.solution_tree(), node_id), is_wanted);
    if projects.is_empty() { Err(format!("There is no project in {} {wanted}.", node.text())) } else { Ok(projects) }
}

/// Returns the files of all projects of the solution whose kind `is_wanted`.
///
/// # Errors
///
/// Returns that no solution is open, or `otherwise` when there is no such project.
fn projects_of_solution(explorer: &SolutionExplorer, is_wanted: fn(NodeKind) -> bool, otherwise: &str) -> Result<Vec<PathBuf>, String> {
    let tree = explorer.shown_tree().ok_or_else(no_solution)?.solution_tree();
    let projects = paths_of(projects_in(tree, tree.root()), is_wanted);
    if projects.is_empty() { Err(otherwise.to_owned()) } else { Ok(projects) }
}

/// Returns the files of the projects that the projects whose nodes `arguments` name, or else the selected ones, reference themselves and that are not loaded
/// (SECTX-051).
///
/// # Errors
///
/// Returns that a node is no project, that none is loaded, or that nothing is missing.
fn direct_dependencies(explorer: &SolutionExplorer, arguments: &CommandArguments, app: &App) -> Result<Vec<PathBuf>, String> {
    let is_loaded = |kind| matches!(kind, NodeKind::Project(_));
    let projects = projects_of_nodes(explorer, arguments, is_loaded, "is not loaded, so what it references is not known")?;
    let service = explorer.solution.read(app);
    let mut missing: Vec<PathBuf> = projects.iter().flat_map(|project| service.missing_dependencies(project)).collect();
    missing.sort_unstable();
    missing.dedup();
    if missing.is_empty() { Err("Every referenced project is loaded already.".to_owned()) } else { Ok(missing) }
}
