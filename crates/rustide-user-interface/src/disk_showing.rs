//! Showing all files of the folders of projects, also those that no project includes (SETOOL-024 to SETOOL-026).

use std::{
    collections::{BTreeSet, HashMap},
    mem,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui::{AppContext as _, AsyncApp, Context, Task, WeakEntity};
use rustide_platform::{FolderDepth, FolderWatch, FolderWatchError, FolderWatchEvent, FolderWatchEvents, PathDestination, is_same_path};
use rustide_workspace::{FolderListing, RememberedShownFiles, ShownDisk, SolutionSession};

use crate::{SolutionService, SolutionState};

/// How long further changes on the disk are waited for, so that a program that writes many files does not have the tree built for each.
const FOLLOWING_DELAY: Duration = Duration::from_millis(200);

/// What reads and follows the folders of the projects that show all their files. Dropping it gives up both.
#[derive(Debug, Default)]
pub(crate) struct DiskShowing {
    /// The folders that somebody has opened and that are still to be read.
    unread: BTreeSet<PathBuf>,
    /// The folders that are being read.
    reading: BTreeSet<PathBuf>,
    /// Reads them.
    read_task: Option<Task<()>>,
    /// Reads which projects showed all files when the solution was open before.
    recall_task: Option<Task<()>>,
    /// The folders whose changes are followed.
    followed: BTreeSet<PathBuf>,
    /// Follows them.
    follow_task: Option<Task<()>>,
    /// Where the files of the projects are, once every link on the way was followed, by their paths in the solution.
    project_places: HashMap<PathBuf, PathDestination>,
    /// Finds that out.
    place_task: Option<Task<()>>,
}

impl SolutionService {
    /// Returns whether the project at `project_path` of the open solution shows all files of its folder (SETOOL-024). The tree may still show it as before.
    pub fn shows_all_files(&self, project_path: &Path) -> bool {
        self.session().is_some_and(|session| session.shown_disk().is_shown_for(project_path))
    }

    /// Returns where the file of the project at `project_path` was found, once every link on the way was followed, or `None` while that is not known yet. An
    /// agent may not have the files shown of a project that leads out of its folders (SETOOL-024, FILEOP-212).
    pub fn place_of_project(&self, project_path: &Path) -> Option<&PathDestination> {
        self.disk_showing.project_places.get(project_path)
    }

    /// Finds out in the background where the projects of the solution are that were not looked for yet, each once.
    pub(crate) fn find_project_places(&mut self, context: &mut Context<'_, Self>) {
        if self.disk_showing.place_task.is_some() {
            return;
        }
        let Some(session) = self.session() else { return };
        let known = &self.disk_showing.project_places;
        let unknown: Vec<PathBuf> = session.solution().project_paths().into_iter().filter(|project| !known.contains_key(project)).collect();
        if unknown.is_empty() {
            return;
        }
        let finding = context.background_spawn(async move {
            let place_of = |project: PathBuf| {
                let place = PathDestination::of(&project);
                (project, place)
            };
            unknown.into_iter().map(place_of).collect::<Vec<_>>()
        });
        self.disk_showing.place_task = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let found = finding.await;
            let is_taken = service.update(task_context, |this, update_context| {
                this.disk_showing.place_task = None;
                this.disk_showing.project_places.extend(found);
                this.find_project_places(update_context);
            });
            if is_taken.is_err() {
                tracing::debug!("the places of the projects were found after the solution service was gone");
            }
        }));
    }

    /// Has the projects at `project_paths` of the open solution show all files of their folders, also those that they do not include (SETOOL-024). That is
    /// remembered for the solution (SETOOL-026). The tree follows, and has what is in a folder once [`Self::read_shown_folders`] was asked for it.
    pub fn show_all_files(&mut self, project_paths: &[PathBuf], context: &mut Context<'_, Self>) {
        self.change_shown_files(project_paths, SolutionSession::show_all_files, context);
    }

    /// Has the projects at `project_paths` of the open solution show only the files that they include (SETOOL-025), and remembers it.
    pub fn show_own_files(&mut self, project_paths: &[PathBuf], context: &mut Context<'_, Self>) {
        self.change_shown_files(project_paths, SolutionSession::show_own_files, context);
    }

    /// Changes with `change` what the projects at `project_paths` show, and remembers it.
    fn change_shown_files(&mut self, project_paths: &[PathBuf], change: fn(&mut SolutionSession, &Path) -> bool, context: &mut Context<'_, Self>) {
        let Some(session) = self.session_mut() else { return };
        let changed_count = project_paths.iter().filter(|path| change(session, path)).count();
        if changed_count == 0 {
            return;
        }
        self.remember_shown_files(context);
        self.follow_shown_folders(context);
        self.catch_up(context);
        context.notify();
    }

    /// Writes in the background which projects show all files, after what was written before.
    fn remember_shown_files(&mut self, context: &Context<'_, Self>) {
        let (Some(folder), Some(session)) = (SolutionState::folder(context), self.session()) else { return };
        let remembered = RememberedShownFiles { projects: session.shown_disk().projects().map(Path::to_path_buf).collect() };
        let solution_folder = session.solution().folder().to_path_buf();
        let before = self.shown_files_saving.take();
        self.shown_files_saving = Some(context.background_spawn(async move {
            if let Some(before) = before {
                before.await;
            }
            if let Err(error) = remembered.write(&folder, &solution_folder) {
                tracing::warn!(%error, "which projects show all files is not remembered");
            }
        }));
    }

    /// Has the projects show all files that did so when the solution, which was just read, was open before (SETOOL-026).
    pub(crate) fn recall_shown_files(&mut self, context: &mut Context<'_, Self>) {
        let (Some(folder), Some(session)) = (SolutionState::folder(context), self.session().cloned()) else { return };
        let before = self.shown_files_saving.take();
        let recalling = context.background_spawn(async move {
            // The same solution can have been closed just now.
            if let Some(before) = before {
                before.await;
            }
            RememberedShownFiles::read(&folder, session.solution())
        });
        self.disk_showing.recall_task = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let remembered = recalling.await;
            let recalled = service.update(task_context, |this, update_context| {
                let Some(open_session) = this.session_mut() else { return };
                let shown_count = remembered.projects.iter().filter(|path| open_session.show_all_files(path)).count();
                if shown_count > 0 {
                    this.follow_shown_folders(update_context);
                    this.catch_up(update_context);
                    update_context.notify();
                }
            });
            if recalled.is_err() {
                tracing::debug!("the solution service was gone before it was known which projects show all files");
            }
        }));
    }

    /// Reads in the background what is in `folders`, which somebody has opened in the tree, and shows it. One that was read already is left out: it is
    /// followed.
    pub fn read_shown_folders(&mut self, folders: impl IntoIterator<Item = PathBuf>, context: &mut Context<'_, Self>) {
        let Some(session) = self.session() else { return };
        let shown_disk = Arc::clone(session.shown_disk());
        let showing = &mut self.disk_showing;
        showing.unread.extend(folders.into_iter().filter(|folder| shown_disk.listing(folder).is_none() && !showing.reading.contains(folder)));
        self.read_next_folders(context);
    }

    /// Reads what is in the folders of the project at `project_path` down to each of `paths`, when it shows all files, and ends once the tree has that. Then
    /// the rows stay when the project does not include `paths` any more, also where nobody has opened a folder yet (FILEOP-222).
    pub fn read_folders_above(&mut self, project_path: &Path, paths: &[PathBuf], context: &mut Context<'_, Self>) -> Task<()> {
        let shown = self.session().map(|session| Arc::clone(session.shown_disk())).filter(|disk| disk.is_shown_for(project_path));
        let Some((shown_disk, project_folder)) = shown.zip(project_path.parent()) else { return Task::ready(()) };
        let folders_of = |path: &PathBuf| path.ancestors().skip(1).take_while(|folder| folder.starts_with(project_folder)).map(Path::to_path_buf).collect();
        let above: BTreeSet<PathBuf> = paths.iter().flat_map(|path| -> Vec<PathBuf> { folders_of(path) }).collect();
        let unread: Vec<PathBuf> = above.into_iter().filter(|folder| shown_disk.listing(folder).is_none()).collect();
        if unread.is_empty() {
            return Task::ready(());
        }
        let reading = context.background_spawn(async move { read_folders(unread) });
        context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let listed = reading.await;
            if service.update(task_context, |this, update_context| this.take_listings(listed, update_context)).is_err() {
                tracing::debug!("the folders of a project were read after the solution service was gone");
            }
        })
    }

    /// Reads the folders that wait for it, unless others are being read: the end of that comes back here.
    fn read_next_folders(&mut self, context: &mut Context<'_, Self>) {
        if self.disk_showing.read_task.is_some() || self.disk_showing.unread.is_empty() {
            return;
        }
        let folders = mem::take(&mut self.disk_showing.unread);
        self.disk_showing.reading.clone_from(&folders);
        let reading = context.background_spawn(async move { read_folders(folders) });
        self.disk_showing.read_task = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let listed = reading.await;
            let shown = service.update(task_context, |this, update_context| {
                this.disk_showing.read_task = None;
                this.disk_showing.reading.clear();
                this.take_listings(listed, update_context);
                this.read_next_folders(update_context);
            });
            if shown.is_err() {
                tracing::debug!("the folders of a project were read after the solution service was gone");
            }
        }));
    }

    /// Shows what the folders in `listed` hold.
    pub(crate) fn take_listings(&mut self, listed: Vec<(PathBuf, FolderListing)>, context: &mut Context<'_, Self>) {
        if self.session_mut().is_some_and(|session| session.set_folder_listings(listed)) {
            self.catch_up(context);
            context.notify();
        }
    }

    /// Returns the folders of the projects that show all files and are not unloaded.
    fn shown_project_folders(&self) -> impl Iterator<Item = PathBuf> {
        let shown = self.session().into_iter().flat_map(|session| session.shown_disk().projects().filter(|project| !session.is_unloaded(project)));
        shown.filter_map(Path::parent).map(Path::to_path_buf)
    }

    /// Follows the folders of the projects that show all files and are not unloaded, and no others, for what other programs change in them (SETOOL-027).
    pub(crate) fn follow_shown_folders(&mut self, context: &mut Context<'_, Self>) {
        let folders: BTreeSet<PathBuf> = self.shown_project_folders().collect();
        if folders == self.disk_showing.followed {
            return;
        }
        self.disk_showing.followed.clone_from(&folders);
        if folders.is_empty() {
            self.disk_showing.follow_task = None;
            return;
        }
        let starting = context.background_spawn(async move { watch_folders(&folders) });
        self.disk_showing.follow_task = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let (_watch, mut events) = match starting.await {
                Ok(watch) => watch,
                Err(error) => {
                    tracing::warn!(%error, "what other programs change in the folders of projects does not show");
                    return;
                }
            };
            while let Some(event) = events.next().await {
                if service.update(task_context, |this, update_context| this.follow_disk_event(event, update_context)).is_err() {
                    return;
                }
                task_context.background_executor().timer(FOLLOWING_DELAY).await;
            }
        }));
    }

    /// Takes in what a watch of the folders of projects that show all files reports. The folders that were read are read again where something has changed, and
    /// a file that a pattern of a project takes joins it, or leaves it when it is gone, as by [`Self::follow_files`]. What projects are made from is not looked
    /// at, so that a build causes no evaluation (OUTSIDE-065).
    pub fn follow_disk_event(&mut self, event: FolderWatchEvent, context: &mut Context<'_, Self>) {
        let paths = match event {
            FolderWatchEvent::Changed { paths } => paths,
            // Everything at and below a changed path is read again.
            FolderWatchEvent::ChangesLost => self.shown_project_folders().collect(),
        };
        self.follow_seen_files(paths, context);
    }
}

/// Returns what each of `folders` holds. This blocks, so it belongs on a background thread.
fn read_folders(folders: impl IntoIterator<Item = PathBuf>) -> Vec<(PathBuf, FolderListing)> {
    folders
        .into_iter()
        .map(|folder| {
            let listing = FolderListing::read(&folder);
            (folder, listing)
        })
        .collect()
}

/// Returns what the folders hold now that `shown_disk` knows and that changes at `paths` can have changed. This blocks, so it belongs on a background thread.
pub(crate) fn read_changed_folders(shown_disk: &ShownDisk, paths: &[PathBuf]) -> Vec<(PathBuf, FolderListing)> {
    if shown_disk.listed_folders().next().is_none() { Vec::new() } else { read_folders(shown_disk.folders_changed_by(paths)) }
}

/// Starts to follow `folders` with everything in them. One inside another is followed with that one. This blocks, so it belongs on a background thread.
fn watch_folders(folders: &BTreeSet<PathBuf>) -> Result<(FolderWatch, FolderWatchEvents), FolderWatchError> {
    let (mut watch, events) = FolderWatch::start()?;
    let is_inside_another = |folder: &Path| folders.iter().any(|other| folder.ancestors().skip(1).any(|above| is_same_path(above, other)));
    for folder in folders.iter().filter(|folder| !is_inside_another(folder)) {
        if let Err(error) = watch.watch(folder, FolderDepth::WithSubfolders) {
            tracing::warn!(%error, "what other programs change in the folder of a project does not show");
        }
    }
    Ok((watch, events))
}
