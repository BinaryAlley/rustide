//! Snapshots in files: opening, saving and adding them to a session, and those that are kept (MEMPROF-045, MEMPROF-100 to MEMPROF-102, MEMPROF-146).

use std::{
    env,
    ffi::OsStr,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{App, AppContext as _, Context, Entity, Task};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter};
use rustide_heap_snapshot::AnalysisProgress;
use rustide_platform::can_be_local_file;
use rustide_user_interface::{
    AgentPermissions, CommandHandler, DELETE_FILES, DocumentEditorFactory, FileAccess, PathDialog, READ_PROGRAM_MEMORY, StatusMessage, agent_refusal,
    permission_refusal, register_document_editor,
};
use rustide_workspace::{KeptHeap, MemoryProfiler, MemorySession, MemorySessionError, MemorySnapshot, OpenedSnapshot, SnapshotCopy, StoredSnapshot};

use crate::{
    background_work::BackgroundWork,
    memory_analysis::MemoryAnalysis,
    memory_profiler_service::MemoryProfilerService,
    profiled_session::{SessionOrigin, sentence},
    profiler_commands::{NOT_OPEN, argument, parameter, register_reading},
    snapshot_commands::snapshot_argument,
};

/// Opens a file with a snapshot in a document of its own (MEMPROF-102).
pub(crate) const OPEN_FILE: CommandId = CommandId::new("memory-profiler.open-file");
/// Adds the snapshot in a file to the session, to compare it (MEMPROF-045).
pub(crate) const ADD_FILE: CommandId = CommandId::new("memory-profiler.add-file");
/// Saves a snapshot to a file (MEMPROF-102).
pub(crate) const SAVE_SNAPSHOT: CommandId = CommandId::new("memory-profiler.save-snapshot");
/// Opens a kept snapshot (MEMPROF-101).
pub(crate) const OPEN_KEPT: CommandId = CommandId::new("memory-profiler.open-kept");

/// The ending of files with a snapshot.
const ENDING: &str = "rtsnapshot";

/// What is said while a file is read.
const READING: &str = "The snapshot is being read from its file...";

/// What is said after a snapshot was saved: that the file tells of the program (MEMPROF-102).
const SAVED: &str = "The snapshot was saved. Its file has the names of the types and static fields of the program.";

/// What is said after one with contents was saved.
const SAVED_WITH_CONTENTS: &str = "The snapshot was saved. Its file has the texts and values that were in the memory of the program, which can be secret.";

/// How the commands name a file.
const FILE: CommandParameter = parameter("path", "The absolute path of the .rtsnapshot file. Without it the user chooses one; an AI agent has to give it.");

/// The input of the commands that open a file.
const FILE_PARAMETERS: &[CommandParameter] = &[FILE];

/// The inputs of [`SAVE_SNAPSHOT`].
const SAVE_PARAMETERS: &[CommandParameter] =
    &[parameter("snapshot", "The number of the snapshot, as the state debug.memory-profiler has it. It has to be given."), FILE];

/// The input of [`OPEN_KEPT`].
const KEPT_PARAMETERS: &[CommandParameter] =
    &[parameter("kept", "The name of the kept snapshot, as the state debug.memory-profiler lists them under kept. It has to be given.")];

/// Registers the commands, which act on `service`, and lets it open files with the ending of snapshots as any other file is opened (MEMPROF-004).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is registered already.
pub(crate) fn register_snapshot_files(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let opening = service.clone();
    let open: CommandHandler = Rc::new(move |arguments, handler_app| {
        let opened_by = opening.clone();
        with_file(arguments, handler_app, move |path, file_app| opened_by.update(file_app, |this, context| this.open_file(&path, context)))
    });
    register_reading(app, Command::new(OPEN_FILE, "Open Memory Snapshot File").with_icon("open-file").with_parameters(FILE_PARAMETERS), open)?;
    let adding = service.clone();
    let add: CommandHandler = Rc::new(move |arguments, handler_app| {
        let analysis = adding.read(handler_app).current().cloned().ok_or(NOT_OPEN)?;
        analysis.read(handler_app).session().ok_or("There is no session to add a snapshot to.")?;
        with_file(arguments, handler_app, move |path, file_app| {
            let access = FileAccess::now(file_app);
            analysis.update(file_app, |this, context| this.read_file(path, Some(access), context));
            Ok(())
        })
    });
    register_reading(app, Command::new(ADD_FILE, "Add Memory Snapshot from File").with_icon("compare").with_parameters(FILE_PARAMETERS), add)?;
    let saving = service.clone();
    let save: CommandHandler = Rc::new(move |arguments, handler_app| save_snapshot(&saving, arguments, handler_app));
    register_reading(app, Command::new(SAVE_SNAPSHOT, "Save Memory Snapshot As").with_icon("save").with_parameters(SAVE_PARAMETERS), save)?;
    let kept = service.clone();
    let open_kept: CommandHandler = Rc::new(move |arguments, handler_app| {
        let name = argument(arguments, "kept")?;
        kept.update(handler_app, |this, context| this.open_kept(name, context))
    });
    register_reading(app, Command::new(OPEN_KEPT, "Open Kept Memory Snapshot").with_parameters(KEPT_PARAMETERS), open_kept)?;
    let opener = service.clone();
    let open_document = Rc::new(move |path: PathBuf, open_app: &mut App| {
        let access = FileAccess::now(open_app);
        opener.update(open_app, |this, context| this.file_document(path, Some(access), context).1)
    });
    register_document_editor(app, DocumentEditorFactory { id: "memory-snapshot", can_open: is_snapshot_file, open: open_document });
    Ok(())
}

/// Returns whether the file at `path` has the ending of snapshots.
fn is_snapshot_file(path: &Path) -> bool {
    path.extension().and_then(OsStr::to_str).is_some_and(|ending| ending.eq_ignore_ascii_case(ENDING))
}

/// Gives the file that `arguments` name to `take`, or the one that the user chooses.
///
/// # Errors
///
/// Returns why the file cannot be used, or what `take` returns.
fn with_file(arguments: &CommandArguments, app: &mut App, take: impl FnOnce(PathBuf, &mut App) -> Result<(), String> + 'static) -> Result<(), String> {
    match path_in(arguments, app)? {
        Some(path) => take(path, app),
        None => {
            PathDialog::File("Open").ask(app, take);
            Ok(())
        }
    }
}

/// Returns the path that `arguments` give, if they give one. An agent has to, since no dialog opens for one, and may use only files in its folders.
///
/// # Errors
///
/// Returns why the path cannot be used, or that an agent gives none.
fn path_in(arguments: &CommandArguments, app: &App) -> Result<Option<PathBuf>, String> {
    let access = FileAccess::now(app);
    let Some(path) = arguments.get(FILE.name).map(PathBuf::from) else {
        return if access.is_unrestricted() { Ok(None) } else { Err(agent_refusal("An AI agent has to give the path of the file.")) };
    };
    access.check(&path, None)?;
    if !path.is_absolute() || !is_snapshot_file(&path) {
        return Err("The file has to be given with its absolute path and the ending .rtsnapshot.".to_owned());
    }
    if !access.is_unrestricted() && !can_be_local_file(&path) {
        return Err(agent_refusal("The path is not that of an ordinary file on this computer."));
    }
    Ok(Some(path))
}

/// Saves the snapshot that `arguments` name to the file that they name, or to the one that the user chooses. An agent could read the texts and values of a
/// snapshot with contents in the file, so it needs the permission for them (MEMPROF-144).
fn save_snapshot(service: &Entity<MemoryProfilerService>, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let id = snapshot_argument(arguments)?;
    let analysis = service.read(app).current().ok_or(NOT_OPEN)?.read(app);
    let has_contents = analysis.snapshot(id)?.heap().is_some_and(KeptHeap::has_contents);
    if has_contents && AgentPermissions::check_reading(app, &READ_PROGRAM_MEMORY).is_err() {
        return Err(permission_refusal(&READ_PROGRAM_MEMORY));
    }
    let path = path_in(arguments, app)?;
    let saved = if has_contents { SAVED_WITH_CONTENTS } else { SAVED };
    let copy = analysis.session().ok_or("There is no session.")?.memory.copy_for_file(id).map_err(|error| sentence(&error))?;
    let (profiler, name) = (analysis.profiler.clone(), file_name_for(analysis.snapshot(id)?.name()));
    if let Some(chosen) = path {
        write_in_background(profiler, copy, chosen, saved, app);
        return Ok(());
    }
    let folder = env::home_dir().unwrap_or_else(env::temp_dir);
    PathDialog::ask_for_new_file(app, &folder, &name, move |chosen, chosen_app| {
        // The dialog has asked whether a file that exists is replaced.
        write_in_background(profiler, copy, chosen, saved, chosen_app);
        Ok(())
    });
    Ok(())
}

/// Returns the name of a file for the snapshot `name`: every character that some system does not allow is a line below.
fn file_name_for(name: &str) -> String {
    let allowed: String = name.chars().map(|letter| if letter.is_alphanumeric() || " -_".contains(letter) { letter } else { '_' }).take(100).collect();
    format!("{}.{ENDING}", allowed.trim())
}

/// Writes `copy` to the file at `path` on a background thread. An agent replaces a file only with the permission to delete files (MEMPROF-142). The status bar
/// says what came of it: `saved`, or what is wrong.
fn write_in_background(profiler: MemoryProfiler, copy: SnapshotCopy, path: PathBuf, saved: &'static str, app: &mut App) {
    let access = FileAccess::now(app);
    let may_replace = access.is_unrestricted() || AgentPermissions::is_on(app, &DELETE_FILES);
    let writing = app.background_executor().spawn(async move {
        let place = access.place_to_write(&path)?;
        let check = || if may_replace || !place.exists() { Ok(()) } else { Err(permission_refusal(&DELETE_FILES)) };
        profiler.save_snapshot(&copy, &place, &check, &AnalysisProgress::default()).map_err(|error| sentence(&error))
    });
    app.spawn(async move |task_app| {
        let message = match writing.await {
            Ok(()) => saved.to_owned(),
            Err(message) => message,
        };
        task_app.update(|written_app| StatusMessage::set(written_app, message));
    })
    .detach();
}

/// Returns the name by which the commands know the kept snapshot `stored`: that of its file without the ending.
pub(crate) fn kept_name(stored: &StoredSnapshot) -> String {
    stored.path.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

impl MemoryAnalysis {
    /// Lists the kept snapshots in the background, for the document without a session (MEMPROF-101).
    pub(crate) fn list_kept(&mut self, context: &Context<'_, Self>) {
        let profiler = self.profiler.clone();
        let listing = context.background_spawn(async move { profiler.stored_snapshots() });
        self.listing_kept = Some(context.spawn(async move |analysis, task_context| {
            let kept = listing.await;
            let shown = analysis.update(task_context, |this, list_context| {
                this.kept = kept;
                list_context.notify();
            });
            if shown.is_err() {
                tracing::debug!("the document was closed while the kept snapshots were listed");
            }
        }));
    }

    /// Reads the snapshot in the file at `path` in the background: into a new session, or into the one that there is (MEMPROF-045, MEMPROF-102). With `access`
    /// that decides whether the file may be used; a kept snapshot has none.
    pub(crate) fn read_file(&mut self, path: PathBuf, access: Option<FileAccess>, context: &mut Context<'_, Self>) {
        let progress = Arc::new(AnalysisProgress::default());
        let (profiler, thread_progress) = (self.profiler.clone(), Arc::clone(&progress));
        let reading = context.background_spawn(async move {
            access.map_or(Ok(()), |access| access.check_on_disk(&path))?;
            profiler.open_snapshot(&path, &thread_progress).map_err(|error| sentence(&error))
        });
        let task: Task<()> = context.spawn(async move |analysis, task_context| {
            let outcome = reading.await;
            if analysis.update(task_context, |this, file_context| this.take_file(outcome, file_context)).is_err() {
                tracing::debug!("the document was closed while its file was read");
            }
        });
        if self.session.is_none() {
            self.programs = None;
            self.release_tables(context);
            self.file_text = Some(READING.to_owned());
        } else {
            self.notice = Some(READING.to_owned());
        }
        self.reading = Some(BackgroundWork::new(progress, task));
        context.notify();
    }

    /// Shows the snapshot that was read from a file, or why there is none.
    fn take_file(&mut self, outcome: Result<OpenedSnapshot, String>, context: &mut Context<'_, Self>) {
        self.reading = None;
        match (outcome, &mut self.session) {
            (Ok(opened), Some(session)) => {
                session.memory.add_opened(opened);
                self.notice = None;
            }
            (Ok(opened), None) => {
                let memory: MemorySession = self.profiler.begin_session_with(opened);
                let first = memory.snapshots().first().map(MemorySnapshot::id);
                self.file_text = None;
                self.follow_memory(memory, SessionOrigin::File, None, context);
                let shown = first.ok_or_else(|| sentence(&MemorySessionError::UnknownSnapshot)).and_then(|id| self.open_snapshot(id, context));
                tracing::debug!(?shown, "a snapshot was opened from a file");
            }
            (Err(reason), Some(_)) => self.notice = Some(reason),
            (Err(reason), None) => self.file_text = Some(reason),
        }
        context.notify();
    }
}

impl MemoryProfilerService {
    /// Opens the snapshot in the file at `path` in a document of its own, or puts that in front when it is open already.
    ///
    /// # Errors
    ///
    /// Returns why the document cannot come to the front.
    fn open_file(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Result<(), String> {
        let access = FileAccess::now(context);
        self.open_from_file(path, Some(access), context)
    }

    /// Opens the kept snapshot that the commands call `name` (MEMPROF-101). Agents reach it only this way, since its folder is closed to them (MEMPROF-146).
    ///
    /// # Errors
    ///
    /// Returns that no kept snapshot with this name is listed.
    fn open_kept(&mut self, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let analysis = self.current().ok_or(NOT_OPEN)?.read(context);
        let kept = analysis.kept.iter().find(|stored| kept_name(stored) == name).ok_or("No kept snapshot with this name is listed.")?;
        let path = kept.path.clone();
        self.open_from_file(&path, None, context)
    }

    /// Opens the snapshot in the file at `path`, which `access` has to allow, or puts its document in front.
    fn open_from_file(&mut self, path: &Path, access: Option<FileAccess>, context: &mut Context<'_, Self>) -> Result<(), String> {
        if let Some(open) = self.analysis_at(path, context) {
            return self.bring_to_front(&open, context);
        }
        let (_, entry) = self.file_document(path.to_path_buf(), access, context);
        self.show_document(entry, context);
        Ok(())
    }
}
