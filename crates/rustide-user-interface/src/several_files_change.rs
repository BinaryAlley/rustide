//! Changing several files as one action, in all of them or in none (RENAME-032, RENAME-033, QUICKACT-028).

use std::{
    collections::HashMap,
    mem,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use futures_channel::oneshot;
use gpui::{App, AppContext as _, AsyncApp, SharedString, Task};
use rustide_commands::CommandOrigin;
use rustide_editor::{PreparedChange, TextToChange};
use rustide_host_protocol::FileEdits;
use rustide_platform::PathDestination;
use rustide_text::{EncodingDetection, ReversibleEdits, TextSnapshot, TextVersion, apply_edits};
use rustide_workspace::{ExpectedText, FileToChange, KnownText, TextFileError};

use crate::{
    AgentConnections, AgentPermissions, CHANGE_CLOSED_FILES, ChangedFile, CommandDispatcher, DocumentEntry, FileAccess, FileChangesError, FileHold,
    FilesInChange, GlobalActions, LeftFile, OpenFiles, OpenSolutionSaves, ReadingTurns, SystemEncoding, UndoDirection,
    closed_file::{check_new_text, read_closed_file},
    document_editors::{editor_for, main_document_well, open_documents},
    drop_in_background,
    files_in_change::{FileKey, file_key},
    files_on_disk::{FileOnDisk, FilesOnDisk, UnchangedFiles},
    global_action_run::{take_back, tell_of},
    loading_from_disk::opened,
};

/// How many files are opened for one change at most (QUICKACT-028).
const MAXIMUM_OPENED_COUNT: usize = 100;

/// Says of a file that it has another text than the one that was searched, to follow its name (RENAME-032).
const CHANGED_SINCE_SEARCHED: &str = "has changed since it was searched";

/// How a change of several files ended.
type Outcome = Result<(), FileChangesError>;

/// What becomes of the files that are not open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClosedFileHandling {
    /// They are opened and stay unsaved, as [`GlobalActions::change_files`] says.
    Opened,
    /// They are written on disk, as [`GlobalActions::change_and_write_files`] says.
    Written,
}

/// Changes `files` as one action called `title`, as [`GlobalActions`] says for each `handling`.
pub(crate) fn change_files(app: &mut App, title: SharedString, files: Vec<FileEdits>, handling: ClosedFileHandling) -> Task<Outcome> {
    let change = SeveralFilesChange { title, origin: CommandDispatcher::origin(app), handling, is_given_up: Arc::default() };
    let waiting = GivesUp(Arc::clone(&change.is_given_up));
    let access = FileAccess::now(app);
    let (sender, outcome) = oneshot::channel();
    // This task goes on when nobody waits any more, because it has to close what it has opened.
    app.spawn(async move |task_app| {
        let ended = change.run(files, access, task_app).await;
        if let Err(FileChangesError::Unusable(error)) = &ended {
            tracing::warn!(%error, "an answer of the language host that changes files was refused");
        }
        if sender.send(ended).is_err() {
            tracing::debug!("nobody waited for the outcome of a change of several files");
        }
    })
    .detach();
    app.spawn(async move |_| {
        let _waiting = waiting;
        outcome.await.unwrap_or(Err(FileChangesError::GivenUp))
    })
}

/// A change of several files that is being made.
struct SeveralFilesChange {
    /// What the action is called.
    title: SharedString,
    /// Who wants it.
    origin: CommandOrigin,
    /// What becomes of the files that are not open.
    handling: ClosedFileHandling,
    /// Whether nobody waits for the outcome any more.
    is_given_up: Arc<AtomicBool>,
}

/// Gives a change up when it is dropped, which does nothing once that has ended.
struct GivesUp(Arc<AtomicBool>);

impl Drop for GivesUp {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// A file to change, once it is known where its path leads.
#[derive(Debug)]
struct WantedFile {
    /// The file with its edits.
    file: FileToChange,
    /// The texts that its content has to be: several when several paths lead to the file.
    expected: Vec<ExpectedText>,
    /// Where its path leads.
    destination: PathDestination,
    /// What tells it from others.
    key: FileKey,
    /// What becomes of it when it is not open.
    handling: ClosedFileHandling,
}

/// The files to change, by whether they are open.
#[derive(Debug)]
struct SortedFiles {
    /// Those that are open.
    open: Vec<Arc<WantedFile>>,
    /// Those that are not.
    closed: Vec<Arc<WantedFile>>,
    /// Keeps others from the closed ones.
    hold: FileHold,
    /// How the encodings of the closed ones are found.
    detection: EncodingDetection,
}

/// A document to change.
#[derive(Debug)]
struct DocumentToChange {
    /// The document.
    entry: DocumentEntry,
    /// What is to be changed in it.
    wanted: Arc<WantedFile>,
    /// The version that it had when it was looked at first. With another one it was edited since.
    version: Option<TextVersion>,
    /// What is put in place, once that is worked out.
    ready: Option<ReadyChange>,
}

/// The change of a document, with what takes it back.
type ReadyChange = (PreparedChange, ReversibleEdits);

/// A document whose change has to be worked out: its place among the others, its text, and what is to be changed.
type ChangeToWorkOut = (usize, TextToChange, Arc<WantedFile>);

impl WantedFile {
    /// Returns the path of the file.
    fn path(&self) -> &Path {
        self.file.path()
    }

    /// Returns the error that says that this file is in the way because of `reason`.
    fn in_the_way(&self, reason: impl Into<String>) -> FileChangesError {
        FileChangesError::File { path: self.path().to_path_buf(), reason: reason.into() }
    }

    /// Checks that `text` is what the edits are for, and returns them. This reads the text, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns that it is another text, or that the edits do not fit into it.
    fn edits_in(&self, text: &TextSnapshot) -> Result<ReversibleEdits, FileChangesError> {
        if self.expected.iter().all(|expected| expected.is(text)) { Ok(self.file.edits_in(text)?) } else { Err(self.is_another_text()) }
    }

    /// Checks that the open document with `text` has the version that the edits are for, if they are for one.
    ///
    /// # Errors
    ///
    /// Returns that it has another one.
    fn check_version(&self, text: &TextSnapshot) -> Result<(), FileChangesError> {
        let is_another = |expected: &ExpectedText| matches!(expected, ExpectedText::Version(_)) && !expected.is(text);
        if self.expected.iter().any(is_another) { Err(self.is_another_text()) } else { Ok(()) }
    }

    /// Checks that the edits are for a file that is not open.
    ///
    /// # Errors
    ///
    /// Returns that they are for a document, which was closed then.
    fn check_closed(&self) -> Result<(), FileChangesError> {
        let is_for_document = self.expected.iter().any(|expected| matches!(expected, ExpectedText::Version(_)));
        if is_for_document { Err(self.in_the_way("was closed meanwhile")) } else { Ok(()) }
    }

    /// Returns the error that says that the file has another text than the one that the edits are for.
    fn is_another_text(&self) -> FileChangesError {
        self.in_the_way(match self.handling {
            ClosedFileHandling::Opened => "has changed since the change was worked out",
            ClosedFileHandling::Written => CHANGED_SINCE_SEARCHED,
        })
    }

    /// Reads the file, which is not open, and checks that its edits can be made in it.
    ///
    /// # Errors
    ///
    /// Returns why they cannot.
    fn check_on_disk(&self, detection: EncodingDetection) -> Result<(), FileChangesError> {
        let file = read_closed_file(self.path(), detection).map_err(|reason| self.in_the_way(reason))?;
        self.edits_in(&TextSnapshot::new(&file.text, TextVersion::default())).map(drop)
    }

    /// Reads the file, which is not open, and returns what is written into it, or `None` when its text stays the same.
    ///
    /// # Errors
    ///
    /// Returns why its edits cannot be made, or that the new text cannot be written as far as that is known before.
    fn on_disk(&self, detection: EncodingDetection) -> Result<Option<FileOnDisk>, FileChangesError> {
        let real_path = self.destination.path().unwrap_or_else(|| self.path());
        let file = read_closed_file(real_path, detection).map_err(|reason| self.in_the_way(reason))?;
        let change = self.edits_in(&TextSnapshot::new(&file.text, TextVersion::default()))?;
        let after = apply_edits(&file.text, change.edits()).map_err(|error| self.in_the_way(format!("refused the change: {error}")))?;
        if after == file.text {
            return Ok(None);
        }
        check_new_text(real_path, (&after, file.encoding), detection).map_err(|reason| self.in_the_way(reason))?;
        let texts = (KnownText::of(&file.text), KnownText::of(&after));
        let changed = ChangedFile::on_disk(self.path().to_path_buf(), self.destination.clone(), change, texts);
        Ok(Some(FileOnDisk { file: changed.clone(), changes: vec![changed] }))
    }
}

impl SeveralFilesChange {
    /// Makes the change of `files`, which `access` allows or not, unless it is given up.
    ///
    /// # Errors
    ///
    /// Returns why no document was changed.
    async fn run(&self, files: Vec<FileEdits>, access: FileAccess, app: &mut AsyncApp) -> Outcome {
        let handling = self.handling;
        let wanted: Arc<[Arc<WantedFile>]> = app.background_spawn(async move { check(files, &access, handling) }).await?.into();
        if wanted.is_empty() {
            return Ok(());
        }
        wait_for_unknown_documents(app).await;
        let SortedFiles { open, closed, hold, detection } = app.update(|hold_app| self.sort(&wanted, hold_app))?;
        let (in_documents, on_disk, _hold) = match self.handling {
            ClosedFileHandling::Opened => {
                let reading = async move {
                    // Nobody else changes the files until all of them were read.
                    let _hold = hold;
                    closed.iter().try_for_each(|file| file.check_on_disk(detection))
                };
                app.background_spawn(reading).await?;
                // An editor that somebody has opened meanwhile waited for that.
                wait_for_unknown_documents(app).await;
                (wanted.to_vec(), Vec::new(), None)
            }
            ClosedFileHandling::Written => {
                let reading = async move { closed.iter().filter_map(|file| file.on_disk(detection).transpose()).collect::<Result<Vec<_>, _>>() };
                (open, app.background_spawn(reading).await?, Some(hold))
            }
        };
        let (mut documents, opened_for_it) = app.update(|open_app| self.open(&in_documents, open_app))?;
        let outcome = self.change_all(&mut documents, on_disk, app).await;
        app.update(|close_app| {
            close_unused(&opened_for_it, close_app);
            drop_in_background(documents.into_iter().map(|document| document.ready).collect::<Vec<_>>(), close_app);
        });
        outcome
    }

    /// Sorts the files `wanted` by whether they are open, and holds those that are not, so that nobody else changes them.
    ///
    /// # Errors
    ///
    /// Returns that an agent may not write those that are not open, that there are too many to open, which one stands in the way because somebody else changes
    /// it or no editor opens it, or which document has another version than the one that the edits are for.
    fn sort(&self, wanted: &[Arc<WantedFile>], app: &mut App) -> Result<SortedFiles, FileChangesError> {
        let (open_files, beside) = (OpenFiles::now(app), OpenFiles::shown_beside(app));
        let (mut open, mut closed) = (Vec::new(), Vec::new());
        for file in wanted {
            match open_files.of_key(&file.key).or_else(|| beside.of_key(&file.key)) {
                Some(entry) => {
                    entry.text_snapshot(app).map_or(Ok(()), |text| file.check_version(&text))?;
                    open.push(Arc::clone(file));
                }
                None => closed.push(Arc::clone(file)),
            }
        }
        if self.handling == ClosedFileHandling::Written && !closed.is_empty() {
            self.check_may_write(app)?;
        }
        if self.handling == ClosedFileHandling::Opened && closed.len() > MAXIMUM_OPENED_COUNT {
            return Err(FileChangesError::TooManyToOpen { count: closed.len() });
        }
        for file in &closed {
            file.check_closed()?;
            if self.handling == ClosedFileHandling::Opened && editor_for(app, file.path()).is_none() {
                return Err(file.in_the_way("has no editor that opens it"));
            }
        }
        let files_in_change = FilesInChange::of(app);
        let is_busy = |file: &&Arc<WantedFile>| files_in_change.try_hold_keys(vec![FileKey::clone(&file.key)]).is_err();
        if let Some(busy) = closed.iter().find(is_busy) {
            return Err(busy.in_the_way("is being changed by something else in Rustide right now"));
        }
        let keys = closed.iter().map(|file| FileKey::clone(&file.key)).collect();
        let hold = files_in_change.try_hold_keys(keys).map_err(|_| FileChangesError::GivenUp)?;
        Ok(SortedFiles { open, closed, hold, detection: SystemEncoding::detection(app) })
    }

    /// Checks that files on disk may be written for whoever wants the change, which an agent needs a permission for (RENAME-034).
    ///
    /// # Errors
    ///
    /// Returns that it is off.
    fn check_may_write(&self, app: &mut App) -> Outcome {
        CommandDispatcher::run_for(app, self.origin, |origin_app| AgentPermissions::check_going_on(origin_app, &[&CHANGE_CLOSED_FILES]))
            .map_err(|refusal| FileChangesError::Refused { refusal })
    }

    /// Returns the documents of the files `wanted`, and those among them that had no tab and get one now, behind the others: they were not open, or only shown
    /// beside something else, as in a comparison (COMPARE-049).
    ///
    /// # Errors
    ///
    /// Returns which file cannot be opened. None is then.
    fn open(&self, wanted: &[Arc<WantedFile>], app: &mut App) -> Result<(Vec<DocumentToChange>, Vec<DocumentEntry>), FileChangesError> {
        let well = main_document_well(app).ok_or(FileChangesError::NoDocumentWell)?;
        let (open_files, beside) = (OpenFiles::now(app), OpenFiles::shown_beside(app));
        let mut opened_for_it = Vec::new();
        let mut open_one = |file: &Arc<WantedFile>, open_app: &mut App| {
            let entry = if let Some(entry) = open_files.of_key(&file.key) {
                entry.clone()
            } else if let Some(entry) = beside.of_key(&file.key) {
                opened_for_it.push(entry.clone());
                entry.clone()
            } else if self.handling == ClosedFileHandling::Written {
                return Err(file.in_the_way("was closed meanwhile"));
            } else {
                file.check_closed()?;
                let editor = editor_for(open_app, file.path()).ok_or_else(|| file.in_the_way("has no editor that opens it"))?;
                let entry = (editor.open)(file.path().to_path_buf(), open_app);
                opened_for_it.push(entry.clone());
                entry
            };
            Ok::<_, FileChangesError>(DocumentToChange { entry, wanted: Arc::clone(file), version: None, ready: None })
        };
        let documents = CommandDispatcher::run_for(app, self.origin, |origin_app| {
            ReadingTurns::line_up(origin_app, |open_app| wanted.iter().map(|file| open_one(file, open_app)).collect::<Result<Vec<_>, _>>())
        })?;
        well.update(app, |open, context| open.open_behind(opened_for_it.clone(), context));
        Ok((documents, opened_for_it))
    }

    /// Writes `files` on disk and then changes `documents`, all or none. What stands in the way in a document is found before anything is written, unless
    /// it comes up later. Then the files are put back.
    ///
    /// # Errors
    ///
    /// Returns why nothing was changed, and which files could not be put back, if there are any.
    async fn change_all(&self, documents: &mut [DocumentToChange], files: Vec<FileOnDisk>, app: &mut AsyncApp) -> Outcome {
        if files.is_empty() {
            return self.change(documents, Some(&[]), app).await;
        }
        self.change(documents, None, app).await?;
        let (saves, _under_way) = app.update(|ways_app| {
            // Reading took time, in which the user can have switched the permission off.
            self.check_may_write(ways_app)?;
            // Rustide does not end in the middle of it.
            let under_way = DocumentEntry::saves(ways_app).begin();
            Ok::<_, FileChangesError>((CommandDispatcher::run_for(ways_app, self.origin, OpenSolutionSaves::now), under_way))
        })?;
        let on_disk = FilesOnDisk { files: files.into(), direction: UndoDirection::Redo, saves, is_given_up: Arc::clone(&self.is_given_up) };
        let changed = self.write_and_change(documents, &on_disk, app).await;
        // It is told in any case, since it can have read the files in between.
        tell_of(&on_disk, app).await;
        changed
    }

    /// Writes `on_disk` and changes `documents`, or puts back what was written.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::change_all`] does.
    async fn write_and_change(&self, documents: &mut [DocumentToChange], on_disk: &FilesOnDisk, app: &mut AsyncApp) -> Outcome {
        let executor = app.background_executor().clone();
        on_disk.write(&executor).await.map_err(not_written)?;
        let Err(cause) = self.change(documents, Some(&on_disk.files), app).await else { return Ok(()) };
        Err(with_left(cause, on_disk.put_back(&executor).await))
    }

    /// Changes `documents` once all of them are read and their changes are worked out, in one turn, and makes that one action with the files `written`. While
    /// nothing was `written` yet, it stops right before.
    ///
    /// # Errors
    ///
    /// Returns why none was changed.
    async fn change(&self, documents: &mut [DocumentToChange], written: Option<&[FileOnDisk]>, app: &mut AsyncApp) -> Outcome {
        for document in documents.iter() {
            opened(&document.entry, app).await;
        }
        loop {
            if self.is_given_up.load(Ordering::Relaxed) {
                return Err(FileChangesError::GivenUp);
            }
            let missing = app.update(|turn_app| CommandDispatcher::run_for(turn_app, self.origin, |origin_app| self.go_on(documents, written, origin_app)))?;
            if missing.is_empty() {
                return Ok(());
            }
            let working = async move { missing.into_iter().map(work_out).collect::<Result<Vec<_>, _>>() };
            for (place, ready) in app.background_spawn(working).await? {
                if let Some(document) = documents.get_mut(place) {
                    document.ready = Some(ready);
                }
            }
        }
    }

    /// Changes `documents`, once the files on disk are `written`, if the changes of all of them are worked out and still fit, and returns none then. Otherwise
    /// it returns those that have to be worked out before: for the first time, or again because a region was collapsed meanwhile.
    ///
    /// # Errors
    ///
    /// Returns which document stands in the way, such as because it was edited meanwhile, or that the agent that wants the change is gone. None is changed
    /// then.
    fn go_on(&self, documents: &mut [DocumentToChange], written: Option<&[FileOnDisk]>, app: &mut App) -> Result<Vec<ChangeToWorkOut>, FileChangesError> {
        // Reading and opening takes time, in which the connection can end or MCP can be switched off (QUICKACT-030).
        if AgentConnections::has_ended(app, self.origin) {
            return Err(FileChangesError::GivenUp);
        }
        let open_files = OpenFiles::now(app);
        let mut missing = Vec::new();
        for (place, document) in documents.iter_mut().enumerate() {
            let DocumentToChange { entry, wanted, version, ready } = document;
            if open_files.with_view(entry.view().entity_id()).is_none() {
                return Err(wanted.in_the_way("was closed meanwhile"));
            }
            entry.check_access(app).map_err(|refusal| FileChangesError::Refused { refusal })?;
            let text = entry.text_to_change(app).ok_or_else(|| wanted.in_the_way("has no text that can be changed"))?;
            let version_now = text.snapshot().version();
            if version.is_some_and(|known| known != version_now) {
                return Err(wanted.in_the_way("was edited meanwhile"));
            }
            wanted.check_version(text.snapshot())?;
            *version = Some(version_now);
            if !ready.as_ref().is_some_and(|(change, _)| entry.takes_change(change, app)) {
                drop_in_background(mem::take(ready), app);
                missing.push((place, text, Arc::clone(wanted)));
            }
        }
        if missing.is_empty()
            && let Some(files) = written
        {
            self.put(documents, files, app)?;
        }
        Ok(missing)
    }

    /// Puts the changes of `documents` in place, each as one step, and makes them one action with the files `written`. When a document refuses, those before it
    /// are put back.
    ///
    /// # Errors
    ///
    /// Returns which document refused, and why.
    fn put(&self, documents: &mut [DocumentToChange], written: &[FileOnDisk], app: &mut App) -> Outcome {
        let (mut changed, mut entries) = (Vec::new(), Vec::new());
        for DocumentToChange { entry, wanted, ready, .. } in documents {
            let Some((prepared, edits)) = ready.take() else { continue };
            let before = prepared.before().clone();
            match entry.put_change(prepared, self.title.clone(), app) {
                Ok(made) => {
                    if let Some((step, after)) = made.zip(entry.text_snapshot(app)) {
                        entries.push((entry.clone(), 1));
                        changed.push(ChangedFile::in_document(entry, step, edits, (before, after), app));
                    }
                }
                Err(reason) => {
                    take_back(entries, UndoDirection::Undo, app);
                    return Err(wanted.in_the_way(format!("refused the change: {reason}")));
                }
            }
        }
        changed.extend(written.iter().map(|file| file.file.clone()));
        GlobalActions::record(app, self.title.clone(), changed);
        Ok(())
    }
}

/// Checks everything in `files` that can be known without their texts, and returns those with something to change, each file once. Whether somebody may use the
/// files is asked before anything else, so that an agent hears nothing about others (QUICKACT-030, RENAME-032).
///
/// # Errors
///
/// Returns that `access` does not allow a file, that the answer cannot be used, or which file has different edits by two paths.
fn check(files: Vec<FileEdits>, access: &FileAccess, handling: ClosedFileHandling) -> Result<Vec<Arc<WantedFile>>, FileChangesError> {
    let refused = |refusal| FileChangesError::Refused { refusal };
    files.iter().try_for_each(|file| access.check(Path::new(&file.path), None)).map_err(refused)?;
    let checked = FileToChange::check_all(files)?;
    let followed = access.with_followed_folders();
    let places = checked.iter().map(|file| followed.follow_in_folders(file.path())).collect::<Result<Vec<_>, _>>().map_err(refused)?;
    let mut wanted: Vec<WantedFile> = Vec::new();
    let mut known: HashMap<FileKey, usize> = HashMap::new();
    for (file, destination) in checked.into_iter().zip(places).filter(|(file, _)| !file.is_empty()) {
        let key = file_key(destination.path().unwrap_or_else(|| file.path()));
        let place = *known.entry(FileKey::clone(&key)).or_insert(wanted.len());
        match wanted.get_mut(place) {
            Some(same) if same.file.has_edits_of(&file) => same.expected.push(file.expected().clone()),
            Some(other) => return Err(other.in_the_way("is changed in different ways by two paths that lead to it")),
            None => wanted.push(WantedFile { expected: vec![file.expected().clone()], file, destination, key, handling }),
        }
    }
    Ok(wanted.into_iter().map(Arc::new).collect())
}

/// Waits until it is known of every open document which file it shows.
async fn wait_for_unknown_documents(app: &mut AsyncApp) {
    let is_unknown = |entry: &DocumentEntry, read_app: &App| entry.is_loading(read_app) && entry.destination(read_app).is_none();
    while let Some(entry) = app.update(|read_app| open_documents(read_app).into_iter().find(|entry| is_unknown(entry, read_app))) {
        opened(&entry, app).await;
    }
}

/// Returns the error that says why files on disk were not written.
fn not_written(UnchangedFiles { cause, left }: UnchangedFiles) -> FileChangesError {
    let error = cause.map_or(FileChangesError::GivenUp, |(path, error)| {
        let reason = match error {
            TextFileError::Changed { .. } => CHANGED_SINCE_SEARCHED.to_owned(),
            TextFileError::Unreadable { .. } | TextFileError::NotText { .. } => format!("cannot be read: {}", error.reason()),
            TextFileError::Unwritable { .. } => format!("cannot be written: {}", error.reason()),
        };
        FileChangesError::File { path, reason }
    });
    with_left(error, left)
}
/// Returns `cause`, with the files `left` that could not be put back, if there are any.
fn with_left(cause: FileChangesError, left: Vec<LeftFile>) -> FileChangesError {
    if left.is_empty() { cause } else { FileChangesError::NotPutBack { cause: Box::new(cause), left } }
}

/// Works out the change of a document, with its place among the others.
///
/// # Errors
///
/// Returns why it cannot be made.
fn work_out((place, text, wanted): ChangeToWorkOut) -> Result<(usize, ReadyChange), FileChangesError> {
    let edits = wanted.edits_in(text.snapshot())?;
    let prepared = text.change(edits.edits().to_vec()).map_err(|error| wanted.in_the_way(format!("refused the change: {error}")))?;
    Ok((place, (prepared, edits)))
}

/// Closes those of `documents`, which were opened for a change, that have nothing of it and that nobody has gone to or edited since.
fn close_unused(documents: &[DocumentEntry], app: &mut App) {
    let Some(well) = main_document_well(app) else { return };
    let used: Vec<_> = well.read(app).tabs().filter(|tab| tab.last_use > 0).map(|tab| tab.entry.view().entity_id()).collect();
    let open_files = OpenFiles::now(app);
    for entry in documents {
        let view = entry.view().entity_id();
        let is_unused = !used.contains(&view) && !entry.is_dirty(app) && entry.step_count(UndoDirection::Undo, app) == 0;
        if is_unused && open_files.with_view(view).is_some() {
            let path = entry.path().to_path_buf();
            if let Err(error) = well.update(app, |open, context| open.close(&path, context)) {
                tracing::warn!(path = %path.display(), %error, "a document that was opened for a change could not be closed");
            }
        }
    }
}
