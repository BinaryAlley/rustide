//! The [`DraggedItems`] type.

use std::path::{Path, PathBuf};

use gpui::Modifiers;
use rustide_platform::{PathSet, is_same_path};
use rustide_user_interface::DropEffect;
use rustide_workspace::{NodeId, SolutionTree};

use crate::{new_item_place::NewItemPlace, project_item::ProjectItem};

/// What is known about the files and folders that are dragged. It is worked out once, in the background, so that what a drop would do is found without going
/// through them again, however many they are (FILEOP-151, FILEOP-152).
#[derive(Debug, Default)]
pub(crate) struct DraggedItems {
    /// The folders among them.
    folders: PathSet,
    /// Every folder above one of them.
    above: PathSet,
    /// The file of the project that all of them are in.
    project: Option<PathBuf>,
    /// The folder of that project that all of them are shown in, or that all of them lie in when they do not come from the tree.
    home: Option<PathBuf>,
}

/// The keys that say what a drop does (FILEOP-152).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DropKeys {
    /// None of them is held.
    None,
    /// Ctrl, or Cmd on macOS, which copies.
    Copy,
    /// Shift, which moves.
    Move,
    /// Both, which link.
    Link,
}

impl DropKeys {
    /// Returns which of them `modifiers` has. `is_secondary` says whether Ctrl is among them, or Cmd on macOS.
    pub(crate) const fn of(modifiers: Modifiers, is_secondary: bool) -> Self {
        match (is_secondary, modifiers.shift) {
            (true, true) => Self::Link,
            (true, false) => Self::Copy,
            (false, true) => Self::Move,
            (false, false) => Self::None,
        }
    }
}

impl DraggedItems {
    /// Returns what is known about the items that `nodes` of `tree` stand for, or `None` when one of them is no file or folder of a project.
    pub(crate) fn of_nodes(tree: &SolutionTree, nodes: &[NodeId]) -> Option<Self> {
        let mut items = Self::default();
        let mut is_first = true;
        for node_id in nodes {
            let item = ProjectItem::of_node(tree, *node_id).ok()?;
            let home = shown_folder(tree, &item)?;
            items.note_place(Some(&item.project_path), &home, is_first);
            items.note_item(&item.path, item.is_folder);
            is_first = false;
        }
        (!is_first).then_some(items)
    }

    /// Returns what is known about the files and folders at `paths`, which another program lets drag. This reads the disk, so it belongs on a background
    /// thread.
    pub(crate) fn of_paths(paths: &[PathBuf]) -> Option<Self> {
        let mut items = Self::default();
        let mut is_first = true;
        for path in paths {
            items.note_place(None, path.parent()?, is_first);
            items.note_item(path, path.is_dir());
            is_first = false;
        }
        (!is_first).then_some(items)
    }

    /// Notes that an item, the first one if `is_first`, is in the project `project` and the folder `home`.
    fn note_place(&mut self, project: Option<&Path>, home: &Path, is_first: bool) {
        if is_first {
            self.project = project.map(Path::to_path_buf);
            self.home = Some(home.to_path_buf());
            return;
        }
        self.project = self.project.take().filter(|known| project.is_some_and(|other| is_same_path(known, other)));
        self.home = self.home.take().filter(|known| is_same_path(known, home));
    }

    /// Notes the item at `path`.
    fn note_item(&mut self, path: &Path, is_folder: bool) {
        if is_folder {
            self.folders.extend([path.to_path_buf()]);
        }
        for folder in path.ancestors().skip(1) {
            // Whatever is above a known folder is known too.
            if self.above.contains(folder) {
                break;
            }
            self.above.extend([folder.to_path_buf()]);
        }
    }

    /// Returns what a drop at `place` does while `keys` are held, or `None` when nothing is possible there. The work for it does not depend on how many items
    /// there are.
    pub(crate) fn effect_at(&self, place: &NewItemPlace, keys: DropKeys) -> Option<DropEffect> {
        let is_in_project = self.project.as_ref().is_some_and(|project| is_same_path(project, place.project_path()));
        let effect = match keys {
            DropKeys::None if is_in_project => DropEffect::Move,
            DropKeys::None | DropKeys::Copy => DropEffect::Copy,
            DropKeys::Move => DropEffect::Move,
            DropKeys::Link => DropEffect::Link,
        };
        let is_possible = match effect {
            DropEffect::Move => !self.is_home(place, is_in_project) && !self.is_inside(place.folder()),
            DropEffect::Copy => !self.is_inside(place.folder()),
            // A project has the files in its own folder already, or leaves them out (FILEOP-036).
            DropEffect::Link => self.folders.is_empty() && place.project_path().parent().is_some_and(|folder| !self.above.contains(folder)),
        };
        is_possible.then_some(effect)
    }

    /// Returns whether everything is at `place` already, in whose project they are if `is_in_project`. What another project links to is not in that place,
    /// wherever its file lies.
    fn is_home(&self, place: &NewItemPlace, is_in_project: bool) -> bool {
        (is_in_project || self.project.is_none()) && self.home.as_ref().is_some_and(|home| is_same_path(home, place.folder()))
    }

    /// Returns whether `folder` is one of the folders that are dragged, or in one of them.
    fn is_inside(&self, folder: &Path) -> bool {
        !self.folders.is_empty() && folder.ancestors().any(|above| self.folders.contains(above))
    }
}

/// Returns the folder on the disk that `item` is shown in, which for a link is not the one that its file lies in.
fn shown_folder(tree: &SolutionTree, item: &ProjectItem) -> Option<PathBuf> {
    let container = tree.node(item.container)?.path()?;
    if is_same_path(container, &item.project_path) { container.parent().map(Path::to_path_buf) } else { Some(container.clone()) }
}

#[cfg(test)]
#[path = "../tests/unit/dragged_items.rs"]
mod tests;
