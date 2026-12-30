//! Open Folder in File Explorer and Open in Terminal: starting a program of the operating system for the folders of nodes (SECTX-047).

use std::path::PathBuf;

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, PermissionNeed};
use rustide_user_interface::{FolderProgram, FolderPrograms, RUN_PROGRAMS, StatusMessage};
use rustide_workspace::{NodeKind, SolutionNode};

use crate::{
    SolutionExplorer,
    explorer_commands::{OPEN_FOLDER, OPEN_IN_TERMINAL, OPTIONAL_NODE_PARAMETERS, OPTIONAL_NODES_PARAMETERS},
    solution_explorer::{no_selection, no_solution},
};

/// The label of [`OPEN_FOLDER`], which names the file manager as the system does.
const OPEN_FOLDER_LABEL: &str = if cfg!(windows) { "Open Folder in File Explorer" } else { "Open Folder in File Manager" };

/// The most folders that are opened at once. Each one gets a window.
const MOST_FOLDERS_OPENED: usize = 10;

/// Returns the commands that start a program for a folder.
pub(crate) fn folder_commands() -> [Command; 2] {
    let runs_programs = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);
    [
        Command::new(OPEN_FOLDER, OPEN_FOLDER_LABEL).with_icon("go-to").with_parameters(OPTIONAL_NODES_PARAMETERS).with_agent_access(runs_programs),
        Command::new(OPEN_IN_TERMINAL, "Open in Terminal").with_icon("terminal").with_parameters(OPTIONAL_NODE_PARAMETERS).with_agent_access(runs_programs),
    ]
}

/// Starts `program` for the folders of the nodes of `explorer` that `arguments` name, or of the selected ones. The status bar says so when that fails later.
///
/// # Errors
///
/// Returns that a node has no folder, that there are too many, or that nothing can start programs here.
pub(crate) fn open_folders(explorer: &Entity<SolutionExplorer>, program: FolderProgram, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let shown = explorer.read(app);
    let nodes = match program {
        FolderProgram::FileManager => shown.nodes_or_selected(arguments)?,
        FolderProgram::Terminal => vec![shown.node_or_selected(arguments.get("node"))?],
    };
    if nodes.len() > MOST_FOLDERS_OPENED {
        return Err(format!("{} folders are selected, and at most {MOST_FOLDERS_OPENED} are opened at once", nodes.len()));
    }
    let tree = shown.shown_tree().ok_or_else(no_solution)?;
    let folders = nodes.iter().map(|node_id| folder_of(tree.node(*node_id).ok_or_else(no_selection)?)).collect::<Result<Vec<_>, _>>()?;
    let opening = FolderPrograms::open(app, program, folders)?;
    let failed_text = match program {
        FolderProgram::FileManager => "The folder cannot be opened",
        FolderProgram::Terminal => "The terminal cannot be opened",
    };
    app.spawn(async move |task_app| {
        if let Err(error) = opening.await {
            task_app.update(|update_app| StatusMessage::set(update_app, format!("{failed_text}: {error}.")));
        }
    })
    .detach();
    Ok(())
}

/// Returns the folder of `node`: its own, or the one that its solution file or project file is in.
///
/// # Errors
///
/// Returns that it has none.
fn folder_of(node: &SolutionNode) -> Result<PathBuf, String> {
    let folder = match node.kind() {
        NodeKind::Solution | NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject => {
            node.path().and_then(|path| path.parent()).map(PathBuf::from)
        }
        NodeKind::Folder | NodeKind::PropertiesFolder | NodeKind::WebRootFolder => node.path().cloned(),
        NodeKind::SolutionFolder
        | NodeKind::UnloadedProjectText
        | NodeKind::Dependencies
        | NodeKind::DependencyGroup(_)
        | NodeKind::Dependency(_)
        | NodeKind::File(_) => None,
    };
    folder.ok_or_else(|| format!("{} has no folder of its own on the disk", node.text()))
}
