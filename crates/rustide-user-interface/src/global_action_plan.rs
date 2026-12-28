//! The [`GlobalActionPlan`] type.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, EntityId, SharedString};
use rustide_commands::{AgentPermission, Guarded, ReadingNeeds};
use rustide_editor::StepId;
use rustide_text::TextSnapshot;

use crate::{
    CHANGE_CLOSED_FILES, ChangedFile, DocumentEntry, FileAccess, GlobalActions, OpenFiles, RENAME_AND_MOVE_FILES, TextByReader, UndoDirection,
    document_editors::open_documents,
    file_rename::{FollowedRename, PlacedRename},
    files_in_change::FileKey,
    files_on_disk::FileOnDisk,
    global_action::GlobalAction,
};

/// Which steps are to be taken back, or made again.
#[derive(Debug, Clone)]
pub(crate) enum Steps {
    /// The last global action, whatever document is active.
    LastAction,
    /// The next ones of a document.
    Of {
        /// The document.
        entry: Box<DocumentEntry>,
        /// How many.
        count: usize,
    },
}

/// What taking steps back, or making them again, changes when global actions are among them. Making it changes nothing.
#[derive(Debug)]
pub(crate) struct GlobalActionPlan {
    /// Which way it goes.
    pub(crate) direction: UndoDirection,
    /// The numbers of the actions, in the order in which they are gone through.
    pub(crate) actions: Vec<u64>,
    /// The numbers of those among them that were asked for. The others stand in the way of these in some document.
    pub(crate) wanted: Vec<u64>,
    /// What the actions are called.
    pub(crate) description: SharedString,
    /// What an agent needs to read that ([`GlobalAction::reading_needs`]).
    pub(crate) needs: ReadingNeeds,
    /// The documents that have steps of the actions.
    pub(crate) documents: Vec<DocumentSteps>,
    /// The documents whose files were changed before they were opened.
    pub(crate) opened: Vec<OpenedDocument>,
    /// The files on disk, which go to the background to be written.
    pub(crate) files: Arc<[FileOnDisk]>,
    /// The files that get another name, with their documents, in this order.
    pub(crate) renames: Vec<FollowedRename>,
    /// The documents where other steps have to be gone through too, in tab order (UNDOREDO-050).
    pub(crate) edited: Vec<DocumentEntry>,
}

/// A document with the number of steps to go through in it.
#[derive(Debug, Clone)]
pub(crate) struct DocumentSteps {
    /// The document.
    pub(crate) entry: DocumentEntry,
    /// How many steps.
    pub(crate) count: usize,
    /// What its steps had as number when the plan was made.
    pub(crate) version: u64,
}

/// A document whose file was changed before it was opened.
#[derive(Debug, Clone)]
pub(crate) struct OpenedDocument {
    /// The document.
    pub(crate) entry: DocumentEntry,
    /// Its text when the plan was made.
    pub(crate) text: TextSnapshot,
    /// The changes to go through, in their order.
    pub(crate) changes: Vec<PlannedChange>,
}

/// What one action did to one file.
#[derive(Debug, Clone)]
pub(crate) struct PlannedChange {
    /// The number of the action.
    pub(crate) action: u64,
    /// What it is called.
    pub(crate) description: SharedString,
    /// What it did.
    pub(crate) file: ChangedFile,
}

impl GlobalActionPlan {
    /// Works out what going through `steps` in `direction` changes.
    ///
    /// # Errors
    ///
    /// Returns why that cannot be done now: there is no such action, files are being written, or a document is still loading that could be one of the files.
    pub(crate) fn new(direction: UndoDirection, steps: &Steps, app: &App) -> Result<Self, String> {
        let word = direction.word().to_lowercase();
        let actions = app.try_global::<GlobalActions>().filter(|actions| !actions.list(direction).is_empty());
        let Some(actions) = actions else { return Err(format!("There is no global action to {word}.")) };
        if actions.is_running() {
            return Err("Rustide is still writing the files of another global action.".to_owned());
        }
        let list = actions.list(direction);
        let open_files = OpenFiles::now(app);
        let mut reach = Reach::new(direction, list, &open_files);
        match steps {
            Steps::LastAction => reach.add(list.len().saturating_sub(1), app)?,
            Steps::Of { entry, count } => reach.add_steps(entry.view().entity_id(), *count, app)?,
        }
        let wanted = reach.chosen.clone();
        reach.complete(app)?;
        let edited = reach.edited_documents(&wanted, steps, app);
        let documents = reach.documents(app);
        let chosen: Vec<&GlobalAction> = reach.chosen.iter().rev().filter_map(|place| list.get(*place)).collect();
        let (opened, files) = files_of(&chosen, &open_files, app)?;
        let renames = renames_of(&chosen, direction, app)?;
        let ids = |places: &BTreeSet<usize>| places.iter().rev().filter_map(|place| list.get(*place)).map(|action| action.id).collect();
        let named: Vec<&GlobalAction> = wanted.iter().rev().filter_map(|place| list.get(*place)).collect();
        let needs = named.iter().fold(ReadingNeeds::default(), |known, action| known.and(action.reading_needs(app)));
        let (description, files) = (describe(&named), files.into());
        Ok(Self { direction, actions: ids(&reach.chosen), wanted: ids(&wanted), description, needs, documents, opened, files, renames, edited })
    }

    /// Returns `message`, which names the actions, with what an agent needs to read it.
    pub(crate) fn guarded<T>(&self, message: T) -> Guarded<T> {
        Guarded::new(message, &self.needs)
    }

    /// Returns `text`, which can name any of the files, with `other` in its place for an agent that may not use each of them, wherever their paths lead
    /// (RENAME-034).
    pub(crate) fn naming_files(&self, text: String, other: String) -> TextByReader {
        TextByReader::new(text).or_without(self.paths(), other)
    }

    /// Returns the paths of all files, and where those lead that are on disk.
    pub(crate) fn paths(&self) -> Vec<PathBuf> {
        let on_disk = self.files.iter().flat_map(|file| [file.file.path(), file.file.real_path()]);
        let steps = self.documents.iter().map(|document| document.entry.path());
        let opened = self.opened.iter().map(|document| document.entry.path());
        on_disk.chain(steps).chain(opened).chain(self.renamed_paths()).map(Path::to_path_buf).collect()
    }

    /// Returns the old and the new paths of the files that get another name.
    pub(crate) fn renamed_paths(&self) -> impl Iterator<Item = &Path> {
        self.renames.iter().map(|rename| rename.placed.names()).flat_map(|names| [names.old_path(), names.new_path()])
    }

    /// Returns the permissions that an agent needs to carry it out.
    pub(crate) fn permissions(&self) -> Vec<&'static AgentPermission> {
        permissions_for(self.writes_files(), !self.renames.is_empty())
    }

    /// Checks that whoever wants it may change every file.
    ///
    /// # Errors
    ///
    /// Returns why not.
    pub(crate) fn check_access(&self, app: &App) -> Result<(), String> {
        let access = FileAccess::now(app);
        if access.is_unrestricted() {
            return Ok(());
        }
        let documents = self.documents.iter().map(|document| &document.entry).chain(self.opened.iter().map(|document| &document.entry));
        documents.into_iter().try_for_each(|entry| entry.check_access(app))?;
        self.files.iter().try_for_each(|file| access.check(file.file.path(), Some(file.file.destination())))?;
        self.renamed_paths().try_for_each(|path| access.check(path, None))
    }

    /// Returns whether files on disk are written.
    pub(crate) fn writes_files(&self) -> bool {
        !self.files.is_empty()
    }

    /// Checks that no document was closed or edited since the plan was made.
    ///
    /// # Errors
    ///
    /// Returns which document was.
    pub(crate) fn check_unchanged(&self, app: &App) -> Result<(), String> {
        let open_files = OpenFiles::now(app);
        let is_open = |entry: &DocumentEntry| open_files.with_view(entry.view().entity_id()).is_some();
        let is_text = |entry: &DocumentEntry, text: &TextSnapshot| entry.text_snapshot(app).is_some_and(|now| now.version() == text.version());
        let edited = self.documents.iter().find(|document| !is_open(&document.entry) || document.entry.step_version(app) != document.version);
        let edited_opened = self.opened.iter().find(|document| !is_open(&document.entry) || !is_text(&document.entry, &document.text));
        match edited.map(|document| &document.entry).or_else(|| edited_opened.map(|document| &document.entry)) {
            Some(entry) => Err(format!("{} was edited or closed meanwhile.", name_of(entry.path()))),
            None => FollowedRename::check_all(&self.renames, app).map_err(|error| format!("{error}.")),
        }
    }

    /// Returns whether `other` changes the same: the same steps of the same documents, and the same files.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        let documents = |plan: &Self| -> HashSet<(EntityId, usize, u64)> {
            plan.documents.iter().map(|document| (document.entry.view().entity_id(), document.count, document.version)).collect()
        };
        let opened = |plan: &Self| -> HashSet<_> { plan.opened.iter().map(|document| (document.entry.view().entity_id(), document.text.version())).collect() };
        self.actions == other.actions
            && self.files.len() == other.files.len()
            && documents(self) == documents(other)
            && opened(self) == opened(other)
            && self.edited.len() == other.edited.len()
            && self.renamed_paths().eq(other.renamed_paths())
    }
}

/// Returns the permissions that an agent needs when files on disk are written and when files get other names (FINDFILES-059, RENAME-034).
pub(crate) fn permissions_for(writes_files: bool, renames_files: bool) -> Vec<&'static AgentPermission> {
    let wanted: [(bool, &'static AgentPermission); 2] = [(writes_files, &CHANGE_CLOSED_FILES), (renames_files, &RENAME_AND_MOVE_FILES)];
    wanted.into_iter().filter(|(is_needed, _)| *is_needed).map(|(_, permission)| permission).collect()
}

/// Returns the names that files get when `actions` are gone through in `direction`, those of one file as one rename, with the documents that go along.
///
/// # Errors
///
/// Returns which file cannot get its name, and why, as far as that is known without the disk.
fn renames_of(actions: &[&GlobalAction], direction: UndoDirection, app: &App) -> Result<Vec<FollowedRename>, String> {
    let mut placed: Vec<PlacedRename> = Vec::new();
    for rename in actions.iter().filter_map(|action| action.rename.as_ref()) {
        let next = rename.in_direction(direction)?;
        match placed.iter_mut().find(|known| known.new_key() == next.old_key()) {
            Some(known) => known.go_on_with(next),
            None => placed.push(next),
        }
    }
    placed.retain(PlacedRename::changes_name);
    let followed = placed.into_iter().map(|rename| FollowedRename::new(rename, app)).collect::<Result<Vec<_>, _>>();
    let checked = followed.and_then(|renames| FollowedRename::check_all(&renames, app).map(|()| renames));
    checked.map_err(|error| format!("{error}."))
}

/// Returns the name of the file at `path`, as messages show it.
pub(crate) fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

/// Returns what `actions`, the first one first, are called together.
fn describe(actions: &[&GlobalAction]) -> SharedString {
    match actions {
        [] => SharedString::default(),
        [only] => only.description.clone(),
        [first, others @ ..] => format!("{} and {} more", first.description, others.len()).into(),
    }
}

/// Returns the files of `actions` that have no step in a document that is open: those that are open by now, and those on disk.
///
/// # Errors
///
/// Returns that a document is still loading, which can be one of them.
fn files_of(actions: &[&GlobalAction], open_files: &OpenFiles, app: &App) -> Result<(Vec<OpenedDocument>, Vec<FileOnDisk>), String> {
    let mut opened: Vec<OpenedDocument> = Vec::new();
    let mut files: Vec<FileOnDisk> = Vec::new();
    // Where the files are in the two lists.
    let mut places: HashMap<&FileKey, usize> = HashMap::new();
    for action in actions {
        for file in action.files.iter().filter(|file| file.document().is_none_or(|document| open_files.with_view(document.view).is_none())) {
            let Some(entry) = open_files.of_key(file.key()) else {
                let place = *places.entry(file.key()).or_insert(files.len());
                match files.get_mut(place) {
                    Some(known) => known.changes.push(file.clone()),
                    None => files.push(FileOnDisk { file: file.clone(), changes: vec![file.clone()] }),
                }
                continue;
            };
            let change = PlannedChange { action: action.id, description: action.description.clone(), file: file.clone() };
            let place = *places.entry(file.key()).or_insert(opened.len());
            if let Some(known) = opened.get_mut(place) {
                known.changes.push(change);
            } else {
                let text = entry.text_snapshot(app).ok_or_else(|| format!("{} is still loading.", name_of(entry.path())))?;
                opened.push(OpenedDocument { entry: entry.clone(), text, changes: vec![change] });
            }
        }
    }
    if !files.is_empty() && open_files.has_unknown() {
        return Err("A document is still loading. Try again when it is there.".to_owned());
    }
    Ok((opened, files))
}

/// Finds out how far the documents have to be gone back, or forward, for some actions, and which other actions that reaches.
struct Reach<'actions> {
    /// Which way it goes.
    direction: UndoDirection,
    /// The actions, the next one last.
    list: &'actions [GlobalAction],
    /// The open documents.
    open_files: &'actions OpenFiles,
    /// Which action a step belongs to, by its place in the list.
    owners: HashMap<(EntityId, StepId), usize>,
    /// The places of the actions to go through.
    chosen: BTreeSet<usize>,
    /// How many steps of each document that takes, and which these are.
    steps: HashMap<EntityId, Vec<StepId>>,
}

impl<'actions> Reach<'actions> {
    /// Returns what reaches nothing yet.
    fn new(direction: UndoDirection, list: &'actions [GlobalAction], open_files: &'actions OpenFiles) -> Self {
        let owners = list
            .iter()
            .enumerate()
            .flat_map(|(place, action)| action.files.iter().filter_map(ChangedFile::document).map(move |document| ((document.view, document.step), place)))
            .collect();
        Self { direction, list, open_files, owners, chosen: BTreeSet::new(), steps: HashMap::new() }
    }

    /// Adds the action at `place`, with the steps that are gone through for it in its documents.
    ///
    /// # Errors
    ///
    /// Returns that a document does not have its step any more.
    fn add(&mut self, place: usize, app: &App) -> Result<(), String> {
        self.chosen.insert(place);
        let files = self.list.get(place).map_or(&[][..], |action| &action.files);
        for document in files.iter().filter_map(ChangedFile::document) {
            let Some(entry) = self.open_files.with_view(document.view) else { continue };
            if self.steps.get(&document.view).is_some_and(|steps| steps.contains(&document.step)) {
                continue;
            }
            let mut steps = entry.step_ids(self.direction, 0..entry.step_count(self.direction, app), app);
            let position = steps.iter().position(|step| *step == document.step);
            let end = position.ok_or_else(|| format!("{} does not have this step any more.", name_of(entry.path())))?;
            steps.truncate(end.saturating_add(1));
            self.steps.insert(document.view, steps);
        }
        Ok(())
    }

    /// Adds the next `count` steps of the document with the view `view`, and the actions they belong to.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::add`] does.
    fn add_steps(&mut self, view: EntityId, count: usize, app: &App) -> Result<(), String> {
        let Some(entry) = self.open_files.with_view(view) else { return Ok(()) };
        self.steps.insert(view, entry.step_ids(self.direction, 0..count, app));
        self.reached().into_iter().try_for_each(|place| self.add(place, app))
    }

    /// Adds the actions that the steps reach, until no other one is reached: Undo takes an action back in all its files or not at all.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::add`] does.
    fn complete(&mut self, app: &App) -> Result<(), String> {
        loop {
            let reached = self.reached();
            if reached.is_empty() {
                return Ok(());
            }
            reached.into_iter().try_for_each(|place| self.add(place, app))?;
        }
    }

    /// Returns the places of the actions that have one of the steps and were not added yet.
    fn reached(&self) -> BTreeSet<usize> {
        let owners = self.steps.iter().flat_map(|(view, steps)| steps.iter().filter_map(|step| self.owners.get(&(*view, *step)).copied()));
        owners.filter(|place| !self.chosen.contains(place)).collect()
    }

    /// Returns the documents where steps are gone through that nobody asked for: those that belong to none of the actions at `wanted`, apart from those of the
    /// document that `asked` names.
    fn edited_documents(&self, wanted: &BTreeSet<usize>, asked: &Steps, app: &App) -> Vec<DocumentEntry> {
        let asked_count = |view: EntityId| match asked {
            Steps::Of { entry, count } if entry.view().entity_id() == view => *count,
            Steps::Of { .. } | Steps::LastAction => 0,
        };
        let is_edited = |entry: &DocumentEntry| {
            let view = entry.view().entity_id();
            let steps = self.steps.get(&view).map_or(&[][..], Vec::as_slice);
            steps.iter().skip(asked_count(view)).any(|step| !self.owners.get(&(view, *step)).is_some_and(|owner| wanted.contains(owner)))
        };
        open_documents(app).into_iter().filter(is_edited).collect()
    }

    /// Returns the documents with the number of steps to go through in each.
    fn documents(&self, app: &App) -> Vec<DocumentSteps> {
        let entries = self.steps.iter().filter_map(|(view, steps)| Some((self.open_files.with_view(*view)?, steps.len())));
        entries.map(|(entry, count)| DocumentSteps { entry: entry.clone(), count, version: entry.step_version(app) }).collect()
    }
}
