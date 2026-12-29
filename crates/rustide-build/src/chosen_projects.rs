//! Which projects a command builds: the ones that its argument names, or the one that the user works with (BUILD-003, BUILD-072).

use std::path::{Path, PathBuf};

use gpui::App;
use rustide_commands::split_list_argument;
use rustide_platform::{PathMap, PathSet};
use rustide_user_interface::{DocumentWell, FileAccess, ProjectUsedLast, SolutionService, ToolWindowInUse};

use crate::build_windows::SOLUTION_EXPLORER_WINDOW;

/// Returns the project that the rows of the Build menu name (BUILD-003): that of the item selected in Solution Explorer while the user works there, or since a
/// document was used, and otherwise that of the active one of `documents`.
pub(crate) fn current_project(solution: &SolutionService, documents: &DocumentWell, app: &App) -> Option<PathBuf> {
    let session = solution.session()?;
    let in_front = || {
        let tree = solution.tree()?;
        tree.node(tree.project_of(documents.active()?.path())?)?.path().cloned()
    };
    // The selected item can be one of the solution before.
    let selected = || ProjectUsedLast::of_selected_item(app).filter(|path| session.project_state(path).is_some()).map(Path::to_path_buf);
    match ToolWindowInUse::current(app) {
        Some(SOLUTION_EXPLORER_WINDOW) => selected(),
        Some(_) => in_front().or_else(selected),
        None => selected().or_else(in_front),
    }
}

/// Returns the projects of `solution` that `argument` names, by their names or the full paths of their files, each once.
///
/// # Errors
///
/// Returns, as a sentence, which of them there is not, or not for whoever asks, or that none is named.
pub(crate) fn named_projects(argument: &str, solution: &SolutionService, app: &App) -> Result<Vec<PathBuf>, String> {
    let session = solution.session().ok_or_else(|| "There is no open solution.".to_owned())?;
    let words = split_list_argument(argument)?;
    if words.is_empty() {
        return Err("Name at least one project.".to_owned());
    }
    let mut known = PathMap::default();
    for path in session.solution().project_paths() {
        known.insert(&path.clone(), path);
    }
    let access = FileAccess::now(app);
    let mut chosen = PathSet::default();
    let mut projects = Vec::new();
    for word in words {
        // An agent cannot find out that way which projects there are outside of its folders.
        let found = match known.get(Path::new(&word)).filter(|path| access.check(path, None).is_ok()) {
            Some(path) => path,
            None => project_called(&word, &known, &access)?,
        };
        if !chosen.contains(found) {
            chosen.extend([found.clone()]);
            projects.push(found.clone());
        }
    }
    Ok(projects)
}

/// Returns the one of the projects `known` that is called `name` and that somebody with `access` may know of.
///
/// # Errors
///
/// Returns, as a sentence, that there is none, or more than one.
fn project_called<'known>(name: &str, known: &'known PathMap<PathBuf>, access: &FileAccess) -> Result<&'known PathBuf, String> {
    let is_called = |path: &Path| path.file_stem().is_some_and(|stem| stem.to_string_lossy().eq_ignore_ascii_case(name));
    let mut found = known.entries().map(|(_, path)| path).filter(|path| is_called(path) && access.check(path, None).is_ok());
    let project = found.next().ok_or_else(|| format!("The solution has no project \"{name}\"."))?;
    if found.next().is_some() {
        return Err(format!("The solution has several projects called \"{name}\". Name the full path of the right one."));
    }
    Ok(project)
}
