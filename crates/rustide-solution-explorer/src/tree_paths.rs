//! Finding the nodes of files and folders in a tree by their names and paths.

use std::{
    iter,
    path::{Path, PathBuf},
    slice,
};

use rustide_platform::{PathSet, is_same_path};
use rustide_workspace::{NodeId, NodeKey, NodeKind, SolutionNode, SolutionTree};

/// Returns the folders that lead from the folder or project `start` of `tree` through `names`, from the outermost to the innermost one, or `None` when one of
/// them is not there. Letter case makes no difference, since the tree shows folders as one that differ only in it.
pub(crate) fn folders_below(tree: &SolutionTree, start: NodeId, names: &[String]) -> Option<Vec<NodeId>> {
    let mut folders = Vec::with_capacity(names.len());
    let mut current = start;
    for name in names {
        let is_named = |node: &SolutionNode| is_folder(node) && node.text().to_lowercase() == name.to_lowercase();
        current = children_of(tree, current).find(|child| tree.node(*child).is_some_and(is_named))?;
        folders.push(current);
    }
    Some(folders)
}

/// Returns the file at `path` that is directly in the folder or project `folder` of `tree`, or shown there under another file, if there is one.
pub(crate) fn file_in(tree: &SolutionTree, folder: NodeId, path: &Path) -> Option<NodeId> {
    files_in(tree, folder).into_iter().find(|file| tree.node(*file).and_then(SolutionNode::path).is_some_and(|own| is_same_path(own, path)))
}

/// Returns the file or folder at `path` that is directly in the folder or project `folder` of `tree`, or a file shown there under another one.
pub(crate) fn item_in(tree: &SolutionTree, folder: NodeId, path: &Path) -> Option<NodeId> {
    let is_there = |node: &SolutionNode| is_folder(node) && node.path().is_some_and(|own| is_same_path(own, path));
    file_in(tree, folder, path).or_else(|| children_of(tree, folder).find(|child| tree.node(*child).is_some_and(is_there)))
}

/// Returns the keys that the file or folder at `path` has in the projects of `tree` whose folders it is in, whether the tree has it or not. Only the projects
/// and the folders on the way are looked at, not the whole tree.
pub(crate) fn keys_at(tree: &SolutionTree, path: &Path) -> Vec<NodeKey> {
    let mut keys = Vec::new();
    let mut pending = vec![tree.root()];
    while let Some(node_id) = pending.pop() {
        let Some(node) = tree.node(node_id) else { continue };
        if matches!(node.kind(), NodeKind::Solution | NodeKind::SolutionFolder) {
            pending.extend(children_of(tree, node_id));
        } else if let (NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject, Some(project)) = (node.kind(), node.path())
            && let Some(names) = names_below(project.parent(), path)
        {
            keys.extend(key_below(tree, node_id, &names, path));
        }
    }
    keys
}

/// Returns the key of the item `path`, which `names` lead to from the project `project` of `tree`. What the tree does not have gets the key that it would
/// have.
fn key_below(tree: &SolutionTree, project: NodeId, names: &[String], path: &Path) -> Option<NodeKey> {
    let (last, folders) = names.split_last()?;
    let mut key = tree.node(project)?.key().clone();
    let mut current = Some(project);
    for name in folders {
        current = current.and_then(|folder| folders_below(tree, folder, slice::from_ref(name))?.last().copied());
        key = key_of_child(tree, current, &key, name);
    }
    let own = current.and_then(|folder| file_in(tree, folder, path).or_else(|| folders_below(tree, folder, slice::from_ref(last))?.last().copied()));
    Some(key_of_child(tree, own, &key, last))
}

/// Returns the key of the node `found` of `tree`, or the one that the child `name` of the node with the key `parent` would have when there is none.
fn key_of_child(tree: &SolutionTree, found: Option<NodeId>, parent: &NodeKey, name: &str) -> NodeKey {
    let known = found.and_then(|node_id| tree.node(node_id)).map(SolutionNode::key).cloned();
    known.unwrap_or_else(|| NodeKey::from(format!("{parent}/{name}").as_str()))
}

/// Returns the names that lead from the folder `project_folder` to `path`, or `None` when it is not below that.
fn names_below(project_folder: Option<&Path>, path: &Path) -> Option<Vec<String>> {
    let project_folder = project_folder?;
    let depth = path.components().count().checked_sub(project_folder.components().count())?;
    // The folder may be spelled another way in `path`.
    let own_folder = path.ancestors().nth(depth).filter(|folder| is_same_path(folder, project_folder))?;
    let below = path.strip_prefix(own_folder).ok()?;
    Some(below.iter().map(|name| name.to_string_lossy().into_owned()).collect())
}

/// Returns whether `node` is a folder of a project.
const fn is_folder(node: &SolutionNode) -> bool {
    matches!(node.kind(), NodeKind::Folder | NodeKind::PropertiesFolder | NodeKind::WebRootFolder)
}

/// Returns the names of everything directly in the folder or project `folder` of `tree`, in lower case, with the files shown under others.
pub(crate) fn names_in(tree: &SolutionTree, folder: NodeId) -> Vec<String> {
    let text_of = |node_id| tree.node(node_id).map(|node| node.text().to_lowercase());
    children_of(tree, folder).chain(files_in(tree, folder)).filter_map(text_of).collect()
}

/// Returns the node that the file at `path` has in a project of `tree` whose folder it is in, if it has one. Only the projects and the folders on the way are
/// looked at, not the whole tree.
pub(crate) fn file_of_a_project(tree: &SolutionTree, path: &Path) -> Option<NodeId> {
    let mut pending = vec![tree.root()];
    while let Some(node_id) = pending.pop() {
        match tree.node(node_id).map(|node| (node.kind(), node.path())) {
            Some((NodeKind::Solution | NodeKind::SolutionFolder, _)) => pending.extend(children_of(tree, node_id)),
            Some((NodeKind::Project(_), Some(project))) => {
                if let Some(file) = file_below(tree, node_id, project.parent(), path) {
                    return Some(file);
                }
            }
            Some(_) | None => {}
        }
    }
    None
}

/// Returns the node that the file at `path` has in the project `project` of `tree`, whose folder on the disk is `project_folder`, if it has one.
fn file_below(tree: &SolutionTree, project: NodeId, project_folder: Option<&Path>, path: &Path) -> Option<NodeId> {
    let mut names = names_below(project_folder, path)?;
    names.pop()?;
    let folder = folders_below(tree, project, &names)?.last().copied().unwrap_or(project);
    file_in(tree, folder, path)
}

/// Returns the path of the node `node_id` of `tree`, or of the next one above it that has one, such as the project file for a node that stands for its
/// dependencies.
pub(crate) fn path_at_or_above(tree: &SolutionTree, node_id: NodeId) -> Option<PathBuf> {
    iter::successors(tree.node(node_id), |node| tree.node(node.parent()?)).find_map(SolutionNode::path).cloned()
}

/// Returns the files and folders among `paths` that are directly in the folder or project `folder` of `tree`, or shown there under a file.
pub(crate) fn items_in(tree: &SolutionTree, folder: NodeId, paths: &PathSet) -> Vec<NodeId> {
    let folders = children_of(tree, folder).filter(|child| tree.node(*child).is_some_and(is_folder));
    let nodes = files_in(tree, folder).into_iter().chain(folders);
    nodes.filter(|node_id| tree.node(*node_id).and_then(SolutionNode::path).is_some_and(|path| paths.contains(path))).collect()
}

/// Returns the files directly in `folder` of `tree`, with those shown under others.
fn files_in(tree: &SolutionTree, folder: NodeId) -> Vec<NodeId> {
    let mut files = Vec::new();
    let mut pending: Vec<NodeId> = children_of(tree, folder).collect();
    while let Some(node_id) = pending.pop() {
        if tree.node(node_id).is_some_and(|node| matches!(node.kind(), NodeKind::File(_))) {
            files.push(node_id);
            pending.extend(children_of(tree, node_id));
        }
    }
    files
}

/// Returns the children of the node `node_id` of `tree`.
fn children_of(tree: &SolutionTree, node_id: NodeId) -> impl Iterator<Item = NodeId> {
    tree.node(node_id).map_or_default(SolutionNode::children).iter().copied()
}

#[cfg(test)]
#[path = "../tests/unit/tree_paths.rs"]
mod tests;
