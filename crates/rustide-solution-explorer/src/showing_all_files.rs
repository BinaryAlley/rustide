//! Show All Files: turning it on and off for projects, and reading the folders that are open in the tree (specs/solution-explorer/toolbar.md, SETOOL-024).

use std::{iter, path::PathBuf, rc::Rc};

use gpui::{App, Context, Entity};
use rustide_user_interface::{CommandHandler, FileAccess, ToolbarButton};
use rustide_workspace::{NodeId, SolutionNode};

use crate::{
    explorer_commands::SHOW_ALL_FILES,
    explorer_tree::ExplorerTree,
    solution_explorer::{SolutionExplorer, no_solution, toolbar_button},
};

/// What an agent is told while Rustide does not know yet where the folder of a project leads.
const UNKNOWN_PLACE: &str = "Rustide is still finding out where the project is. Try again in a moment.";

impl SolutionExplorer {
    /// Returns whether Show All Files can be turned on or off: a loaded project or something in one is selected. While that is the solution, or nothing, there
    /// is no project to do it for.
    pub(crate) fn can_toggle_all_files(&self, app: &App) -> bool {
        self.projects_with(None, app).is_ok()
    }

    /// Has the project that the node with the key `key` is in, or those of the selected nodes, show all files of their folders, or only their own when all of
    /// them show all already (SETOOL-024, SETOOL-025).
    ///
    /// # Errors
    ///
    /// Returns why not: there is no such node, it is in no loaded project, or an agent may not use the project.
    pub(crate) fn toggle_all_files(&mut self, key: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let projects = self.projects_with(key, context)?;
        let access = FileAccess::now(context);
        projects.iter().try_for_each(|project| access.check(project, None))?;
        if !access.is_unrestricted() {
            let solution = self.solution.read(context);
            for project in &projects {
                access.check(project, Some(solution.place_of_project(project).ok_or(UNKNOWN_PLACE)?))?;
            }
        }
        self.solution.update(context, |solution, solution_context| {
            if projects.iter().all(|project| solution.shows_all_files(project)) {
                solution.show_own_files(&projects, solution_context);
            } else {
                solution.show_all_files(&projects, solution_context);
            }
        });
        context.notify();
        Ok(())
    }

    /// Returns whether `node` stands for a file or folder that its project does not include and that whoever asks may not use, by its name or by where the
    /// folder was found that it is in (SETOOL-024, FILEOP-217).
    pub(crate) fn is_withheld(&self, node: &SolutionNode, app: &App) -> bool {
        if !node.is_excluded() {
            return false;
        }
        let access = FileAccess::now(app);
        if access.is_unrestricted() {
            return false;
        }
        let Some(path) = node.path() else { return true };
        let session = self.solution.read(app).session();
        let listing = session.zip(path.parent()).and_then(|(open, folder)| open.shown_disk().listing(folder));
        access.check(path, listing.and_then(|listed| listed.destination())).is_err()
    }

    /// Returns the button, which is checked while all files of the selected projects are shown (SETOOL-024).
    pub(crate) fn show_all_files_button(&self, app: &App) -> ToolbarButton {
        let solution = self.solution.read(app);
        let is_on = self.projects_with(None, app).is_ok_and(|projects| projects.iter().all(|project| solution.shows_all_files(project)));
        toolbar_button(SHOW_ALL_FILES, "show-all-files", "Show All Files").checked(is_on)
    }

    /// Returns the files of the projects that the node with the key `key`, or else each selected node, is in, each once.
    ///
    /// # Errors
    ///
    /// Returns that there is no such node, or that one is in no loaded project.
    fn projects_with(&self, key: Option<&str>, app: &App) -> Result<Vec<PathBuf>, String> {
        let tree = self.shown_tree().ok_or_else(no_solution)?;
        let nodes = match key {
            Some(key) => vec![self.find_node(key)?],
            None => tree.selected_nodes(),
        };
        let mut projects: Vec<PathBuf> = Vec::new();
        for node_id in nodes {
            let project =
                self.project_with(tree, node_id, app).ok_or_else(|| "this works only for a project that is loaded and for what is in it".to_owned())?;
            if !projects.contains(&project) {
                projects.push(project);
            }
        }
        if projects.is_empty() { Err("select a project or something in one first".to_owned()) } else { Ok(projects) }
    }

    /// Returns the file of the loaded project that the node `node_id` of `tree` is or is in.
    fn project_with(&self, tree: &ExplorerTree, node_id: NodeId, app: &App) -> Option<PathBuf> {
        let mut above = iter::successors(tree.node(node_id), |below| tree.node(below.parent()?));
        above.find(|node| self.loaded_project(node, app).is_some())?.path().cloned()
    }

    /// Has the folders read that are open in the tree and were not yet, so that nothing is read that nobody looks at (SETOOL-024).
    pub(crate) fn read_open_folders(&self, context: &mut Context<'_, Self>) {
        let folders = self.full_tree.as_ref().map_or_default(ExplorerTree::unread_open_folders);
        if !folders.is_empty() {
            self.solution.update(context, |solution, solution_context| solution.read_shown_folders(folders, solution_context));
        }
    }
}

/// Returns the handler of [`SHOW_ALL_FILES`], acting on `explorer`.
pub(crate) fn all_files_handler(explorer: Entity<SolutionExplorer>) -> CommandHandler {
    Rc::new(move |arguments, app| explorer.update(app, |this, context| this.toggle_all_files(arguments.get("node"), context)))
}
