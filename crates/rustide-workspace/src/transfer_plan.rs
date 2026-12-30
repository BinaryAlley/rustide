//! The [`TransferPlan`], [`Transfer`] and [`LinkTransfer`] types.

use std::path::{Path, PathBuf};

use rustide_host_protocol::ProjectItem;
use rustide_platform::{PathMap, is_same_path, path_after_rename};
use rustide_text::EncodingDetection;

use crate::{
    EntryChangeError, EntryRemoval, ItemPlanError, LoadedProject, ProjectFileChange, ShownDisk, SolutionSession,
    entry_rename::usual_kind,
    entry_transfer::{AddedEntry, EntryTransfer},
    file_nesting::file_name_of,
    left_out::StayingOut,
    project_entries::read_text,
    project_patterns::ProjectPatterns,
};

/// What comes into a folder of a project, by Paste or as existing files (FILEOP-035, FILEOP-036, FILEOP-122). All paths are absolute.
#[derive(Debug, Clone, Default)]
pub struct Transfer {
    /// The file of the project that it comes into.
    pub project: PathBuf,
    /// The folder that was chosen for it, or an empty path when that is one of the project in any case.
    pub folder: PathBuf,
    /// The chosen files and folders that move, of which those of [`Self::moved`] are parts.
    pub moved_items: Vec<PathBuf>,
    /// Every file that moves, each with the path that it had and the one that it gets.
    pub moved: Vec<(PathBuf, PathBuf)>,
    /// Every folder that moves, in the same way.
    pub moved_folders: Vec<(PathBuf, PathBuf)>,
    /// Every file that is copied, each with the path of the original and its own one. Both are the same for a file that is there already and only has to
    /// become part of the project.
    pub copied: Vec<(PathBuf, PathBuf)>,
    /// The files that the project only links to from then on, or shows elsewhere.
    pub links: Vec<LinkTransfer>,
    /// The files and folders that were chosen, by the paths that they had. One that is left out of the project whose folder it lies in, without a row in the
    /// tree, becomes part of the project that it comes into; everything else that is left out stays so (FILEOP-223).
    pub chosen: Vec<PathBuf>,
    /// Whether everything becomes part of the project, also what was left out, as Add Existing Item wants it (FILEOP-035).
    pub takes_in_left_out: bool,
}

/// A file that a project only links to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkTransfer {
    /// The file of the project that links to it so far, or `None` when it is a new link.
    pub from_project: Option<PathBuf>,
    /// The file.
    pub path: PathBuf,
    /// Its new place in the tree: the names of the folders from the project's one and its own, with `/` between them.
    pub place: String,
}

/// What a [`Transfer`] changes in the project files, and what the projects have to follow (FILEOP-091).
#[derive(Debug, Clone, Default)]
pub struct TransferPlan {
    /// What is written into project files, in the order of their paths.
    project_files: Vec<ProjectFileChange>,
    /// What the project files do not name any more.
    without_entry: Vec<(PathBuf, EntryRemoval)>,
    /// The items that project files name from then on.
    with_entry: Vec<(PathBuf, Vec<ProjectItem>)>,
}

impl TransferPlan {
    /// Creates the plan for `transfer` in the solution of `session`; how the encoding of the project files is found is up to `detection`. A project that the
    /// files leave loses its entries for them, and one that only links to them, or that they stay in, has their new paths. The project that they come into
    /// gets entries for those that no pattern of it takes. This reads the project files, so it belongs on a background thread, with a clone of the session.
    ///
    /// # Errors
    ///
    /// Returns the file that would have to change with it when Rustide cannot do that (FILEOP-082, FILEOP-092, FILEOP-097), or that the project leaves out the
    /// folder that the files come into.
    pub fn new(session: &SolutionSession, transfer: &Transfer, detection: EncodingDetection) -> Result<Self, ItemPlanError> {
        if let Some(path) = transfer.moved_items.iter().find_map(|path| session.file_that_names(path)) {
            return Err(ItemPlanError::WouldChange { path });
        }
        let old_paths = EntryRemoval::new(transfer.moves().map(|(old, _)| old.clone()));
        // This finds every entry that is concerned, and refuses those that cannot follow.
        let naming = if transfer.moves().next().is_none() { Vec::new() } else { ProjectFileChange::of_removal(session, &old_paths, detection)? };
        let mut before: PathMap<String> = PathMap::default();
        for change in naming {
            before.insert(change.path(), change.before().to_owned());
        }
        for change in transfer.link_changes(session, detection)? {
            before.insert(change.path(), change.before().to_owned());
        }
        let staying = StayingOut::of_transfer(session, transfer);
        let mut plan = Self::default();
        for (project_path, project) in session.projects_in_order() {
            let is_target = is_same_path(project_path, &transfer.project);
            let known = before.get(project_path);
            if known.is_none() && !is_target {
                continue;
            }
            let ties = is_target.then(|| ties_of(session, transfer));
            let part = ProjectPart::of((transfer, &staying), (project_path, project), ties.as_ref(), session.shown_disk())?;
            plan.take(&part, project_path, known, detection)?;
        }
        plan.project_files = staying.keep_out(session, plan.project_files, detection)?;
        Ok(plan)
    }

    /// Creates the plan that makes `change`, if there is one, in the file of the project at `project_path`. Then this names nothing of `leaving` any more, and
    /// has `included`.
    pub(crate) fn of_project(project_path: PathBuf, change: Option<ProjectFileChange>, leaving: Option<EntryRemoval>, included: Vec<ProjectItem>) -> Self {
        let without_entry = leaving.map(|removal| (project_path.clone(), removal)).into_iter().collect();
        let with_entry = if included.is_empty() { Vec::new() } else { vec![(project_path, included)] };
        Self { project_files: change.into_iter().collect(), without_entry, with_entry }
    }

    /// Returns what is written into project files, in the order of their paths.
    pub fn project_files(&self) -> &[ProjectFileChange] {
        &self.project_files
    }

    /// Returns the project files that do not name files any more, each with these.
    pub fn without_entry(&self) -> &[(PathBuf, EntryRemoval)] {
        &self.without_entry
    }

    /// Returns the project files that name more items than before, or give a link another place, each with these items.
    pub fn with_entry(&self) -> &[(PathBuf, Vec<ProjectItem>)] {
        &self.with_entry
    }

    /// Takes in what `part` changes in the project file at `project_path`, whose text is `known` when it was read already.
    ///
    /// # Errors
    ///
    /// Returns why the file cannot change.
    fn take(&mut self, part: &ProjectPart, project_path: &Path, known: Option<&String>, detection: EncodingDetection) -> Result<(), ItemPlanError> {
        if part.transfer.is_empty() && part.leaving.is_none() {
            return Ok(());
        }
        let unreadable = || EntryChangeError::NotAProject { path: project_path.to_path_buf(), reason: "Rustide cannot read its text".to_owned() };
        let before = match known {
            Some(text) => text.clone(),
            None => match read_text(project_path, detection).ok().flatten() {
                Some(file) => file.text,
                // Nothing but new entries has to be written into a file that names nothing that moves.
                None if part.added.is_empty() => return Ok(()),
                None => return Err(unreadable().into()),
            },
        };
        let without = part.leaving.as_ref().map(|leaving| leaving.change(project_path, &before)).transpose()?.flatten();
        let text = without.as_ref().unwrap_or(&before);
        let after = part.transfer.change(project_path, text)?.or(without);
        if let Some(changed) = after.filter(|changed| *changed != before) {
            self.project_files.push(ProjectFileChange::new(project_path.to_path_buf(), before, changed));
        }
        self.without_entry.extend(part.leaving.clone().map(|leaving| (project_path.to_path_buf(), leaving)));
        if !part.added.is_empty() {
            self.with_entry.push((project_path.to_path_buf(), part.added.clone()));
        }
        Ok(())
    }
}

impl Transfer {
    /// Returns every file and folder that moves, each with the path that it had and the one that it gets.
    fn moves(&self) -> impl Iterator<Item = &(PathBuf, PathBuf)> {
        self.moved.iter().chain(&self.moved_folders)
    }

    /// Returns what taking out the links that change would change in the projects that have them. That tells whether their entries can be found.
    ///
    /// # Errors
    ///
    /// Returns why one of the entries cannot change.
    fn link_changes(&self, session: &SolutionSession, detection: EncodingDetection) -> Result<Vec<ProjectFileChange>, ItemPlanError> {
        let mut projects: Vec<&PathBuf> = self.links.iter().filter_map(|link| link.from_project.as_ref()).collect();
        projects.sort_unstable();
        projects.dedup();
        let change_of = |project: &PathBuf| {
            let links = self.links.iter().filter(|link| link.from_project.as_ref() == Some(project)).map(|link| link.path.clone());
            ProjectFileChange::of_removed_links(session, project, &links.collect::<Vec<_>>(), detection).transpose()
        };
        projects.into_iter().filter_map(change_of).collect()
    }
}

/// What a [`Transfer`] means for one project.
struct ProjectPart {
    /// What leaves the project, if something does.
    leaving: Option<EntryRemoval>,
    /// What else changes in its entries.
    transfer: EntryTransfer,
    /// The items that it has from then on by entries, or whose link gets another place.
    added: Vec<ProjectItem>,
}

impl ProjectPart {
    /// Works out what `transfer`, of which `outside` belongs to no project, means for `project`, whose file is at `project_path`. `ties` are the names that new
    /// files are tied to when the files come into this project, and `disk` says which projects show what they do not include.
    ///
    /// # Errors
    ///
    /// Returns that the project leaves out a folder that files come into.
    fn of(
        (transfer, outside): (&Transfer, &StayingOut),
        (project_path, project): (&Path, Option<&LoadedProject>),
        ties: Option<&PathMap<String>>,
        disk: &ShownDisk,
    ) -> Result<Self, ItemPlanError> {
        let folder = project_path.parent().unwrap_or(project_path);
        let has = |path: &Path| project.is_some_and(|evaluated| evaluated.items.contains(path));
        let is_inside = |path: &Path| path_after_rename(path, folder, folder).is_some();
        let is_target = ties.is_some();
        // The folder is in the tree although it is not in the project, and so is what comes into it (SECTX-041).
        let goes_outside = disk.is_shown_for(project_path)
            && !(transfer.takes_in_left_out || transfer.folder.as_os_str().is_empty())
            && project.is_some_and(|evaluated| evaluated.leaves_folder_out(&transfer.folder));
        // What replaces a file of the project needs no second entry, and what lies in another project's folder belongs to it alone.
        let (leaving, staying): (Vec<_>, Vec<_>) = transfer.moves().partition(|(old, new)| if is_target { goes_outside || has(new) } else { is_inside(old) });
        let is_link_here = |link: &&LinkTransfer| link.from_project.as_deref().is_some_and(|from| is_same_path(from, project_path));
        let leaving_links = transfer.links.iter().filter(|link| !is_target && is_link_here(link)).map(|link| link.path.clone());
        let gone: Vec<PathBuf> = leaving.into_iter().map(|(old, _)| old.clone()).chain(leaving_links).collect();
        let mut entries = match ties {
            Some(known) if !goes_outside => new_entries((transfer, outside), (project_path, project), known, disk.is_shown_for(project_path))?,
            Some(_) | None => Vec::new(),
        };
        let mut added: Vec<ProjectItem> = entries.iter().map(item_of).collect();
        let mut places = Vec::new();
        for link in transfer.links.iter().filter(|_| is_target) {
            let known = project.and_then(|evaluated| evaluated.items.iter().find(|item| is_same_path(Path::new(&item.path), &link.path)));
            let kind = known.map_or_else(|| usual_kind(&link.path), |item| item.item_type.as_str());
            let entry = AddedEntry { path: link.path.clone(), kind: kind.to_owned(), tied_to: None, link: Some(link.place.clone()) };
            if is_link_here(&link) {
                added.push(ProjectItem { dependent_upon: known.and_then(|item| item.dependent_upon.clone()), ..item_of(&entry) });
                places.push((link.path.clone(), link.place.clone()));
            } else if known.is_none() {
                added.push(item_of(&entry));
                entries.push(entry);
            }
        }
        Ok(Self { leaving: (!gone.is_empty()).then(|| EntryRemoval::new(gone)), transfer: EntryTransfer::new(staying, places, entries), added })
    }
}

/// Returns the entries that the files of `transfer` need in `project`, whose file is at `project_path` and which they come into: those that no pattern takes
/// and that the project does not have, also not under the path that they had. `ties` has the names that they are tied to. When the project
/// `shows_all_files`, what comes into a folder that it leaves out gets none. Neither does what is among `outside`.
///
/// # Errors
///
/// Returns that the project leaves out a folder that one of them comes into, which the tree does not show.
fn new_entries(
    (transfer, outside): (&Transfer, &StayingOut),
    (project_path, project): (&Path, Option<&LoadedProject>),
    ties: &PathMap<String>,
    shows_all_files: bool,
) -> Result<Vec<AddedEntry>, ItemPlanError> {
    let Some(project) = project else { return Ok(Vec::new()) };
    let patterns = ProjectPatterns::of(project_path, project);
    let is_listing = project.item_patterns.is_empty();
    let mut entries = Vec::new();
    let new_files = transfer.moved.iter().map(|(old, new)| (Some(old), new)).chain(transfer.copied.iter().map(|(_, new)| (None, new)));
    for (old, new) in new_files {
        let is_moved_by_entry = old.is_some_and(|path| project.has_by_entry(path));
        if project.items.contains(new) || is_moved_by_entry || patterns.item_type_of(new).is_some() {
            continue;
        }
        let is_left_out = !is_listing && !new.parent().is_some_and(|folder| patterns.take_files_in(folder));
        if is_left_out && shows_all_files {
            // The folder is in the tree although it is not in the project, and so is what comes into it (SECTX-041).
            continue;
        }
        if is_left_out {
            return Err(ItemPlanError::FolderLeftOut { path: project_path.to_path_buf() });
        }
        if outside.has(new) {
            continue;
        }
        entries.push(AddedEntry { path: new.clone(), kind: usual_kind(new).to_owned(), tied_to: ties.get(new).cloned(), link: None });
    }
    Ok(entries)
}

/// Returns the names of the files that those of `transfer` are tied to in the projects of `session`, by their new paths, as far as both go to the same folder.
fn ties_of(session: &SolutionSession, transfer: &Transfer) -> PathMap<String> {
    let mut new_paths: PathMap<&PathBuf> = PathMap::default();
    for (old, new) in transfer.moved.iter().chain(&transfer.copied) {
        new_paths.insert(old, new);
    }
    let mut ties = PathMap::default();
    for item in session.evaluated_projects().flat_map(|project| project.items.iter()) {
        let old = Path::new(&item.path);
        let Some((tie, new)) = item.dependent_upon.as_deref().zip(new_paths.get(old)) else { continue };
        let owner = new_paths.get(&old.with_file_name(file_name_of(tie))).filter(|owner| owner.parent() == new.parent());
        if let Some(name) = owner.and_then(|path| path.file_name()) {
            ties.insert(new, name.to_string_lossy().into_owned());
        }
    }
    ties
}

/// Returns the item that a project has by `entry`.
fn item_of(entry: &AddedEntry) -> ProjectItem {
    ProjectItem {
        item_type: entry.kind.clone(),
        path: entry.path.to_string_lossy().into_owned(),
        link: entry.link.clone(),
        dependent_upon: entry.tied_to.clone(),
    }
}

#[cfg(test)]
#[path = "../tests/unit/transfer_plan.rs"]
mod tests;
