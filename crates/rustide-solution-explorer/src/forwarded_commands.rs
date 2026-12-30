//! The rows of the context menus that other features carry out: building the projects of a node, running its tests, starting its project and updating its
//! packages. Each runs the command of that feature with the file of the node, and is dimmed while no such feature is installed (SECTX-045).

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, AgentPermission, Command, CommandArguments, CommandError, CommandId, CommandOutcome, PermissionNeed, list_argument_item};
use rustide_user_interface::{CommandDispatcher, MANAGE_PACKAGES, MANAGE_SOLUTION_PACKAGES, RUN_PROGRAMS};
use rustide_workspace::{DependencyGroupKind, NodeId, NodeKey, NodeKind, SolutionTree};

use crate::{
    SolutionExplorer,
    explorer_commands::{OPTIONAL_NODE_PARAMETERS, OPTIONAL_NODES_PARAMETERS, SELECT_NODE},
    solution_explorer::no_selection,
};

/// The solution's menu: Rebuild Solution (SECTX-045).
const REBUILD_SOLUTION: CommandId = CommandId::new("solution-explorer.rebuild-solution");
/// The solution's menu: Clean Solution (SECTX-045).
const CLEAN_SOLUTION: CommandId = CommandId::new("solution-explorer.clean-solution");
/// The menus of projects and of solution folders: Build (SECTX-012, SECTX-029).
const BUILD: CommandId = CommandId::new("solution-explorer.build");
/// The menus of projects and of solution folders: Rebuild (SECTX-012, SECTX-029).
const REBUILD: CommandId = CommandId::new("solution-explorer.rebuild");
/// A project's menu: Clean (SECTX-012).
const CLEAN: CommandId = CommandId::new("solution-explorer.clean");
/// A project's menu: Pack (SECTX-012).
const PACK: CommandId = CommandId::new("solution-explorer.pack");
/// The menus of the solution, of projects and of C# files: Run Tests (SECTX-026).
const RUN_TESTS: CommandId = CommandId::new("solution-explorer.run-tests");
/// A project's menu: Show in Test Explorer (SECTX-026).
const SHOW_IN_TEST_EXPLORER: CommandId = CommandId::new("solution-explorer.show-in-test-explorer");
/// A project's menu: Debug > Start New Instance (SECTX-027).
const START_NEW_INSTANCE: CommandId = CommandId::new("solution-explorer.start-new-instance");
/// A project's menu: Debug > Start Without Debugging (SECTX-027).
const START_WITHOUT_DEBUGGING: CommandId = CommandId::new("solution-explorer.start-without-debugging");
/// A project's menu: Debug > Step Into New Instance (SECTX-027).
const STEP_INTO_NEW_INSTANCE: CommandId = CommandId::new("solution-explorer.step-into-new-instance");
/// The menu of the solution: Manage NuGet Packages for Solution... (SECTX-010).
const MANAGE_PACKAGES_FOR_SOLUTION: CommandId = CommandId::new("solution-explorer.manage-packages-for-solution");
/// The menus of the Packages group and of a package: Update... (SECTX-016, SECTX-034).
const UPDATE_PACKAGES: CommandId = CommandId::new("solution-explorer.update-packages");
/// The menu of a reference to a project: Navigate to Project (SECTX-033).
const NAVIGATE_TO_PROJECT: CommandId = CommandId::new("solution-explorer.navigate-to-project");

/// Builds the solution. The feature that builds brings it, and the next six. It can be used whenever something can be built.
const BUILD_THE_SOLUTION: CommandId = CommandId::new("build.build-solution");
/// Builds the solution from scratch.
const REBUILD_THE_SOLUTION: CommandId = CommandId::new("build.rebuild-solution");
/// Deletes what earlier builds of the solution produced.
const CLEAN_THE_SOLUTION: CommandId = CommandId::new("build.clean-solution");
/// Builds the projects that it is given.
const BUILD_PROJECTS: CommandId = CommandId::new("build.build-project");
/// Builds the projects that it is given from scratch.
const REBUILD_PROJECTS: CommandId = CommandId::new("build.rebuild-project");
/// Deletes what earlier builds of the projects that it is given produced.
const CLEAN_PROJECTS: CommandId = CommandId::new("build.clean-project");
/// Makes NuGet packages of the projects that it is given.
const PACK_PROJECTS: CommandId = CommandId::new("build.pack");
/// Runs all tests. The feature with the tests brings it, and the next three.
const RUN_ALL_TESTS: CommandId = CommandId::new("test.run-all");
/// Runs the tests of the project or the file that it is given.
const RUN_CHOSEN_TESTS: CommandId = CommandId::new("test.run");
/// Shows the list of the tests.
const VIEW_TEST_EXPLORER: CommandId = CommandId::new("view.test-explorer");
/// Starts the project that it is given under the debugger. The feature that starts programs brings it, and the next two.
const START: CommandId = CommandId::new("debug.start");
/// Starts the project that it is given without the debugger. It can be used whenever one of the three can start something.
const START_ALONE: CommandId = CommandId::new("debug.start-without-debugging");
/// Starts the project that it is given under the debugger and pauses at its first statement.
const STEP_INTO: CommandId = CommandId::new("debug.step-into");
/// Shows a page of the NuGet window. The feature with that window brings it.
const SHOW_PACKAGES_PAGE: CommandId = CommandId::new("packages.show-page");
/// Takes a package out of the project whose NuGet window is in front. The feature with that window brings it.
const UNINSTALL_PACKAGE: CommandId = CommandId::new("packages.uninstall");

/// What an agent needs to run something that runs programs the solution names.
const RUNS_PROGRAMS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// The rows that can act on several nodes at once (SECTX-042).
const FOR_SEVERAL: [CommandId; 3] = [BUILD, REBUILD, CLEAN];

/// Runs a command of another feature for the node that the arguments name, or else the selected one, and returns the number of the operation that it started,
/// if any.
type Forwarding = fn(&Entity<SolutionExplorer>, &CommandArguments, &mut App) -> Result<Option<u64>, String>;

/// A row whose work another feature does.
struct ForwardedCommand {
    /// The command of the row.
    command: Command,
    /// The command of the other feature that has to be there and enabled, or `None` when the row needs no other feature.
    needs: Option<CommandId>,
    /// What the row does.
    run: Forwarding,
}

/// The rows, top to bottom as the menus have them.
const FORWARDED: [ForwardedCommand; 14] = [
    ForwardedCommand {
        command: Command::new(REBUILD_SOLUTION, "Rebuild Solution").with_agent_access(RUNS_PROGRAMS),
        needs: Some(BUILD_THE_SOLUTION),
        run: |_, _, app| forward(REBUILD_THE_SOLUTION, &CommandArguments::default(), app),
    },
    ForwardedCommand {
        command: Command::new(CLEAN_SOLUTION, "Clean Solution").with_agent_access(RUNS_PROGRAMS),
        needs: Some(BUILD_THE_SOLUTION),
        run: |_, _, app| forward(CLEAN_THE_SOLUTION, &CommandArguments::default(), app),
    },
    ForwardedCommand {
        command: Command::new(BUILD, "Build").with_icon("build").with_agent_access(RUNS_PROGRAMS),
        needs: Some(BUILD_THE_SOLUTION),
        run: |explorer, arguments, app| build_projects(explorer, BUILD_PROJECTS, arguments, app),
    },
    ForwardedCommand {
        command: Command::new(REBUILD, "Rebuild").with_agent_access(RUNS_PROGRAMS),
        needs: Some(BUILD_THE_SOLUTION),
        run: |explorer, arguments, app| build_projects(explorer, REBUILD_PROJECTS, arguments, app),
    },
    ForwardedCommand {
        command: Command::new(CLEAN, "Clean").with_agent_access(RUNS_PROGRAMS),
        needs: Some(BUILD_THE_SOLUTION),
        run: |explorer, arguments, app| build_projects(explorer, CLEAN_PROJECTS, arguments, app),
    },
    ForwardedCommand {
        command: Command::new(PACK, "Pack").with_agent_access(RUNS_PROGRAMS),
        needs: Some(BUILD_THE_SOLUTION),
        run: |explorer, arguments, app| build_projects(explorer, PACK_PROJECTS, arguments, app),
    },
    ForwardedCommand {
        command: Command::new(RUN_TESTS, "Run Tests").with_icon("run-tests").with_agent_access(RUNS_PROGRAMS),
        needs: Some(RUN_ALL_TESTS),
        run: run_tests,
    },
    ForwardedCommand {
        command: Command::new(SHOW_IN_TEST_EXPLORER, "Show in Test Explorer"),
        needs: Some(VIEW_TEST_EXPLORER),
        run: |_, _, app| forward(VIEW_TEST_EXPLORER, &CommandArguments::default(), app),
    },
    ForwardedCommand {
        command: Command::new(START_NEW_INSTANCE, "Start New Instance").with_icon("start").with_agent_access(RUNS_PROGRAMS),
        needs: Some(START_ALONE),
        run: |explorer, arguments, app| start_project(explorer, START, arguments, app),
    },
    ForwardedCommand {
        command: Command::new(START_WITHOUT_DEBUGGING, "Start Without Debugging").with_icon("start-without-debugging").with_agent_access(RUNS_PROGRAMS),
        needs: Some(START_ALONE),
        run: |explorer, arguments, app| start_project(explorer, START_ALONE, arguments, app),
    },
    ForwardedCommand {
        command: Command::new(STEP_INTO_NEW_INSTANCE, "Step Into New Instance").with_icon("step-into").with_agent_access(RUNS_PROGRAMS),
        needs: Some(START_ALONE),
        run: |explorer, arguments, app| start_project(explorer, STEP_INTO, arguments, app),
    },
    ForwardedCommand {
        command: Command::new(MANAGE_PACKAGES_FOR_SOLUTION, "Manage NuGet Packages for Solution...").with_icon("packages"),
        needs: Some(MANAGE_SOLUTION_PACKAGES),
        run: |_, _, app| forward(MANAGE_SOLUTION_PACKAGES, &CommandArguments::default(), app),
    },
    ForwardedCommand {
        command: Command::new(UPDATE_PACKAGES, "Update...").with_agent_access(RUNS_PROGRAMS),
        needs: Some(MANAGE_PACKAGES),
        run: update_packages,
    },
    ForwardedCommand { command: Command::new(NAVIGATE_TO_PROJECT, "Navigate to Project").with_shortcut("F12"), needs: None, run: navigate_to_project },
];

/// Returns the commands of the rows.
pub(crate) fn forwarded_commands() -> [Command; 14] {
    FORWARDED.map(|forwarded| {
        let parameters = if FOR_SEVERAL.contains(&forwarded.command.id) { OPTIONAL_NODES_PARAMETERS } else { OPTIONAL_NODE_PARAMETERS };
        forwarded.command.with_parameters(parameters)
    })
}

/// Registers `command`, acting on `explorer`, when it is one of the rows here. Returns `None` when it is not.
pub(crate) fn register_forwarded(command: &Command, explorer: &Entity<SolutionExplorer>, app: &mut App) -> Option<Result<(), CommandError>> {
    let ForwardedCommand { needs, run, .. } = FORWARDED.into_iter().find(|forwarded| forwarded.command.id == command.id)?;
    let acting = explorer.clone();
    let registered = CommandDispatcher::register_maybe_starting(app, command.clone(), Rc::new(move |arguments, run_app| run(&acting, arguments, run_app)));
    if let Some(needed) = needs.filter(|_| registered.is_ok()) {
        let is_enabled = move |enabled_app: &App| CommandDispatcher::is_implemented(enabled_app, needed) && CommandDispatcher::is_enabled(enabled_app, needed);
        CommandDispatcher::set_enablement(app, command.id, Rc::new(is_enabled));
    }
    Some(registered)
}

/// Runs the command `id` of another feature with `arguments`, and returns the number of the operation that it started, if any.
fn forward(id: CommandId, arguments: &CommandArguments, app: &mut App) -> Result<Option<u64>, String> {
    match CommandDispatcher::run(id, arguments, app) {
        CommandOutcome::Started { operation } => Ok(Some(operation)),
        CommandOutcome::Completed | CommandOutcome::Asked { .. } => Ok(None),
        CommandOutcome::NotImplemented { message } | CommandOutcome::Failed { message } => Err(message),
        CommandOutcome::Unknown => Err(format!("nothing is installed that has the command {id}", id = id.as_str())),
    }
}

/// Runs the command `id`, which builds in one way or another, for the projects of the nodes, or for all projects in one that is a solution folder (BUILD-006),
/// each project once. All of them are one build.
fn build_projects(explorer: &Entity<SolutionExplorer>, id: CommandId, arguments: &CommandArguments, app: &mut App) -> Result<Option<u64>, String> {
    let shown = explorer.read(app);
    let nodes = shown.nodes_or_selected(arguments)?;
    if id == PACK_PROJECTS && nodes.len() > 1 {
        return Err("Pack acts on one project.".to_owned());
    }
    let tree = shown.shown_tree().ok_or_else(no_selection)?;
    let mut known = HashSet::new();
    let mut projects = Vec::new();
    for node_id in nodes {
        let node = tree.node(node_id).ok_or_else(no_selection)?;
        let of_node = match (node.kind(), node.path()) {
            (NodeKind::SolutionFolder, _) => projects_in(tree.solution_tree(), node_id),
            (NodeKind::Project(_) | NodeKind::FailedProject, Some(path)) => vec![path.clone()],
            _ => return Err(format!("{} is not a project", node.text())),
        };
        if of_node.is_empty() {
            return Err(format!("There is no project in {}.", node.text()));
        }
        projects.extend(of_node.into_iter().filter(|path| known.insert(path.clone())));
    }
    let named: Option<Vec<String>> = projects.iter().map(|path| list_argument_item(&path.to_string_lossy())).collect();
    let named = named.ok_or_else(|| "The path of a project has both a semicolon and a double quote, so it cannot be named among others.".to_owned())?;
    forward(id, &CommandArguments::default().with("projects", named.join(";")), app)
}

/// Returns the files of the projects in the solution folder `folder` of `tree` and in those below it, loaded or not. The files of a folder, of which there can
/// be many, come after its folders and projects, so none of them is looked at but the first.
fn projects_in(tree: &SolutionTree, folder: NodeId) -> Vec<PathBuf> {
    let mut projects = Vec::new();
    let mut waiting = vec![folder];
    while let Some(node) = waiting.pop().and_then(|node_id| tree.node(node_id)) {
        for (child_id, child) in node.children().iter().filter_map(|child_id| tree.node(*child_id).map(|child| (*child_id, child))) {
            if matches!(child.kind(), NodeKind::Project(_) | NodeKind::FailedProject) {
                projects.extend(child.path().cloned());
            } else if child.kind() == NodeKind::SolutionFolder {
                waiting.push(child_id);
            } else {
                break;
            }
        }
    }
    projects
}

/// Runs the tests of the node: all of the solution, or those of the project or of the file.
fn run_tests(explorer: &Entity<SolutionExplorer>, arguments: &CommandArguments, app: &mut App) -> Result<Option<u64>, String> {
    let shown = explorer.read(app);
    let node_id = shown.node_or_selected(arguments.get("node"))?;
    let node = shown.shown_tree().and_then(|tree| tree.node(node_id)).ok_or_else(no_selection)?;
    let argument = match node.kind() {
        NodeKind::Solution => return forward(RUN_ALL_TESTS, &CommandArguments::default(), app),
        NodeKind::Project(_) | NodeKind::FailedProject => "project",
        NodeKind::File(_) => "file",
        NodeKind::SolutionFolder
        | NodeKind::Dependencies
        | NodeKind::DependencyGroup(_)
        | NodeKind::Dependency(_)
        | NodeKind::UnloadedProjectText
        | NodeKind::PropertiesFolder
        | NodeKind::WebRootFolder
        | NodeKind::Folder => return Err(format!("{} has no tests of its own.", node.text())),
    };
    let path = node.path().ok_or_else(|| format!("{} has no tests of its own.", node.text()))?.to_string_lossy().into_owned();
    forward(RUN_CHOSEN_TESTS, &CommandArguments::default().with(argument, path), app)
}

/// Starts the project of the node with the command `id`, whichever is the startup project.
fn start_project(explorer: &Entity<SolutionExplorer>, id: CommandId, arguments: &CommandArguments, app: &mut App) -> Result<Option<u64>, String> {
    let path = explorer.read(app).project_at(arguments.get("node"))?;
    forward(id, &CommandArguments::default().with("project", path.to_string_lossy()), app)
}

/// Opens the NuGet window of the node's project at the packages that have an update. Nothing is updated before the user chooses it there.
fn update_packages(explorer: &Entity<SolutionExplorer>, arguments: &CommandArguments, app: &mut App) -> Result<Option<u64>, String> {
    let path = explorer.read(app).project_file_of(arguments.get("node"), app)?;
    forward(MANAGE_PACKAGES, &CommandArguments::default().with("project", path.to_string_lossy()), app)?;
    forward(SHOW_PACKAGES_PAGE, &CommandArguments::default().with("page", "updates"), app)
}

/// Returns whether a feature is installed that takes packages out of projects.
pub(crate) fn can_uninstall_packages(app: &App) -> bool {
    CommandDispatcher::is_implemented(app, UNINSTALL_PACKAGE)
}

/// Returns what an agent needs to have the package `name` uninstalled: what the command that does it names (REFS-023).
pub(crate) fn needs_of_uninstalling(name: &str, app: &App) -> Result<Vec<&'static AgentPermission>, &'static str> {
    let Some(command) = CommandDispatcher::command(app, UNINSTALL_PACKAGE) else { return Ok(Vec::new()) };
    CommandDispatcher::agent_needs(app, &command, &CommandArguments::default().with("package", name))
}

/// Uninstalls the package `name` from the project at `project` as the button of its NuGet window does, which opens for that and shows how it goes (REFS-023).
///
/// # Errors
///
/// Returns why nothing begins.
pub(crate) fn uninstall_package(project: &Path, name: &str, app: &mut App) -> Result<Option<u64>, String> {
    if !can_uninstall_packages(app) {
        return Err("Nothing is installed that removes packages.".to_owned());
    }
    forward(MANAGE_PACKAGES, &CommandArguments::default().with("project", project.to_string_lossy()), app)?;
    forward(UNINSTALL_PACKAGE, &CommandArguments::default().with("package", name), app)
}

impl SolutionExplorer {
    /// Returns the name of the package that the node with the key `key`, or the selected one, stands for, if it is one.
    pub(crate) fn package_at(&self, key: Option<&str>) -> Option<String> {
        let node_id = self.node_or_selected(key).ok()?;
        let node = self.shown_tree()?.node(node_id)?;
        if node.kind() != NodeKind::Dependency(DependencyGroupKind::Packages) {
            return None;
        }
        // The row has the version in parentheses after the name, which has no space itself.
        node.text().split_whitespace().next().map(str::to_owned)
    }
}

/// Selects the project that the node, a reference, refers to. A search that does not show it is cleared.
fn navigate_to_project(explorer: &Entity<SolutionExplorer>, arguments: &CommandArguments, app: &mut App) -> Result<Option<u64>, String> {
    let project = explorer.read(app).referenced_project(arguments.get("node"), app)?;
    let key = NodeKey::of_project(&project);
    explorer.update(app, |this, context| this.clear_search_hiding(key.as_str(), context));
    forward(SELECT_NODE, &CommandArguments::default().with("node", key.as_str()), app)
}
