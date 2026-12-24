//! File > Save As, and the file that a new document gets when it is saved (specs/shell/file-commands.md, FILECMD-047 to FILECMD-052).

use std::{
    env,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, Entity, EntityId, Task};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter, ParameterKind};
use rustide_platform::{PathDestination, is_same_path, plain_path, plain_path_on_disk};

use crate::{
    AgentPermissions, BreakpointService, CommandDispatcher, DELETE_FILES, DocumentEdits, DocumentEntry, DocumentError, DocumentSaveAs, DocumentWell,
    FileAccess, FilesInChange, GlobalActions, MaybeStartingCommandHandler, PathDialog, SaveTarget, SolutionService, StatusMessage,
    document_commands::{NOT_SAVED, SAVE_RESULT_NOTE, SAVED_MESSAGE, save_failure_message},
    document_editors::main_document_well,
    options_window::OptionsWindow,
    permission_refusal,
    save_service::SaveService,
    saving_documents::{SaveProblem, SavePurpose, save_documents},
};

/// File > Save As...: writes the active document to another file, whose document it is from then on.
pub(crate) const SAVE_AS: CommandId = CommandId::new("file.save-as");

/// The input of the command.
const PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The absolute path of the file to write. Without it the user is asked with the dialog of the operating system, which an agent never gets.",
    kind: ParameterKind::Path,
    is_required: false,
}];

/// What an agent needs. Whether the file is there is only known once a background thread looks at the disk, so the refusal comes from there (FILECMD-052).
const ACCESS: AgentAccess = AgentAccess::DependsOnState { explanation: "It needs the permission Delete Files to write over a file that is there." };

/// The characters that some file system does not take in the name of a file.
const NOT_IN_NAMES: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// Registers File > Save As, which acts on the active one of `documents`. `service` gives an agent the number of the save.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the command is already registered.
pub(crate) fn register_save_as(app: &mut App, documents: &Entity<DocumentWell>, service: &Entity<SaveService>) -> Result<(), CommandError> {
    let (documents, service) = (documents.clone(), service.clone());
    let save: MaybeStartingCommandHandler = Rc::new(move |arguments, handler_app| {
        let active = documents.read(handler_app).active().cloned().ok_or_else(|| DocumentError::NoDocument.to_string())?;
        let document = active.changed_by_commands(handler_app);
        save_as(document, arguments, handler_app)?;
        Ok(SaveService::number_for_agent(&service, true, handler_app))
    });
    let command = Command::new(SAVE_AS, "Save As...").with_parameters(PARAMETERS).with_agent_access(ACCESS).with_result_note(SAVE_RESULT_NOTE);
    CommandDispatcher::register_maybe_starting(app, command, save)?;
    CommandDispatcher::set_agent_needs(app, SAVE_AS, Rc::new(|_, _| Ok(Vec::new())));
    Ok(())
}

/// Starts saving `document` to the path in `arguments`, or to the one that the user chooses in the dialog. The status bar says how it went.
///
/// # Errors
///
/// Returns why nothing was started: the document has no text or is closed to the agent that wants this, the path may not be used, or there is none.
fn save_as(document: DocumentEntry, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    document.check_access(app).map_err(|refusal| save_failure_message(document.full_name(app), &refusal))?;
    if document.text_snapshot(app).is_none() {
        return Err(format!("{} has no text that can be saved.", document.full_name(app)));
    }
    let origin = CommandDispatcher::origin(app);
    let is_agent = matches!(origin, CommandOrigin::Agent(_));
    let given = arguments.get("path").filter(|path| !path.is_empty()).map(PathBuf::from);
    if let Some(path) = &given {
        if !path.is_absolute() {
            return Err(format!("{} is not an absolute path", path.display()));
        }
        FileAccess::now(app).check(path, None).map_err(|refusal| save_failure_message(path.display(), &refusal))?;
    } else if is_agent {
        return Err("Say with path where to save the document. The dialog that asks for a file is for the user only.".to_owned());
    }
    // The dialog has asked about a file that is there; nobody has when the path was given (FILECMD-052).
    let may_replace = given.is_none() || is_agent && AgentPermissions::is_on(app, &DELETE_FILES);
    let choosing = match given {
        Some(path) => Task::ready(Ok(Some(path))),
        None => choose_file(&document, app)?,
    };
    app.spawn(async move |task_app| {
        let mut named = Vec::new();
        let saved = match choosing.await {
            Ok(Some(path)) => {
                named.push(path.clone());
                let target = SaveTarget { path, may_replace };
                task_app.update(|save_app| CommandDispatcher::run_for(save_app, origin, |origin_app| save_to_file(document, target, origin_app))).await
            }
            Ok(None) => return,
            Err(message) => Err(SaveProblem::Failed(message)),
        };
        task_app.update(|status_app| match saved {
            Ok(()) => StatusMessage::set(status_app, SAVED_MESSAGE),
            Err(SaveProblem::Failed(message)) => StatusMessage::set_naming_files(status_app, message, named, NOT_SAVED),
            Err(SaveProblem::Cancelled(_)) => {}
        });
    })
    .detach();
    Ok(())
}

/// Asks the user for the file of `document` with the dialog of the operating system, which suggests its name and starts in its folder, in the one of the open
/// solution, or in the user's own (FILECMD-047). The task ends with the path, with `None` when the user chose none, or with why the dialog did not open.
///
/// # Errors
///
/// Returns why nobody can be asked now: another such dialog is open, or the options window is.
pub(crate) fn choose_file(document: &DocumentEntry, app: &mut App) -> Result<Task<Result<Option<PathBuf>, String>>, String> {
    OptionsWindow::check_may_open_dialog(CommandDispatcher::origin(app), app)?;
    if PathDialog::is_any_open(app) {
        return Err("A dialog for a file or folder is open already. Close it first.".to_owned());
    }
    let own_file = document.is_file_document().then(|| document.path());
    let of_solution = || Some(SolutionService::main(app)?.read(app).session()?.solution().path().parent()?.to_path_buf());
    let folder = own_file.and_then(Path::parent).map(Path::to_path_buf).or_else(of_solution).or_else(env::home_dir).unwrap_or_default();
    let name = own_file.and_then(Path::file_name).map_or_else(|| document.title(app).to_string(), |name| name.to_string_lossy().into_owned());
    let suggested = name.replace(|character: char| NOT_IN_NAMES.contains(&character) || character.is_control(), "_");
    Ok(PathDialog::choose_new_file(app, &folder, &suggested))
}

/// Writes `document` to the file `target` on behalf of whoever wants it now, and makes it the document of that file (FILECMD-048, FILECMD-049). For its own
/// file this is an ordinary save. The status bar is left to the caller. The task ends with why nothing was changed, if so (FILECMD-050).
pub(crate) fn save_to_file(document: DocumentEntry, target: SaveTarget, app: &mut App) -> Task<Result<(), SaveProblem>> {
    let origin = CommandDispatcher::origin(app);
    let SaveTarget { path: asked, may_replace } = target;
    let named = asked.clone();
    let failed = move |reason: &str| SaveProblem::Failed(save_failure_message(named.display(), reason));
    let looking = app.background_spawn(async move {
        let path = plain_path(&asked).or_else(|| plain_path_on_disk(&asked))?;
        let destination = PathDestination::of(&path);
        Some((path, destination))
    });
    app.spawn(async move |task_app| {
        let (path, destination) = looking.await.ok_or_else(|| failed("its links lead to each other, or cannot be read"))?;
        if document.is_file_document() && is_same_path(document.path(), &path) {
            let started = task_app.update(|save_app| {
                CommandDispatcher::run_for(save_app, origin, |origin_app| {
                    // An agent has waited for the look at the disk.
                    AgentPermissions::check_going_on(origin_app, &[])?;
                    Ok(save_documents(vec![document], SavePurpose::SAVING, origin_app))
                })
            });
            return started.map_err(|reason: String| failed(&reason))?.await.map(drop);
        }
        let getting_ready = task_app.update(|start_app| {
            CommandDispatcher::run_for(start_app, origin, |origin_app| {
                check_is_free(&document, &path, origin_app)?;
                Ok(document.as_it_is_now(origin_app).get_ready(origin_app))
            })
        });
        getting_ready.map_err(|reason: String| failed(&reason))?.await.map_err(|reason| failed(&reason))?;
        let started = task_app.update(|start_app| {
            CommandDispatcher::run_for(start_app, origin, |origin_app| {
                check_is_free(&document, &path, origin_app)?;
                if FilesInChange::of(origin_app).rename_end(&destination).is_some() {
                    return Err("another file is getting this name right now".to_owned());
                }
                let written_count = DocumentEdits::edit_count(origin_app, document.path());
                Ok((document.save_as(SaveTarget { path: path.clone(), may_replace }, destination, origin_app), written_count))
            })
        });
        let (writing, written_count) = started.map_err(|reason: String| failed(&reason))?;
        match writing.await.map_err(|reason| failed(&reason))? {
            DocumentSaveAs::Written(take) => task_app
                .update(|taken_app| {
                    CommandDispatcher::run_for(taken_app, origin, |origin_app| move_document(&document, &path, take, written_count, origin_app))
                })
                .map_err(|reason| failed(&reason)),
            DocumentSaveAs::FileExists => Err(failed(&task_app.update(|refused_app| replacing_refusal(origin, refused_app)))),
        }
    })
}

/// Returns why `origin` may not replace the file that is there. An agent has waited until now, so MCP itself can be off (MCPOPTIONS-043).
fn replacing_refusal(origin: CommandOrigin, app: &App) -> String {
    match origin {
        CommandOrigin::Agent(_) => AgentPermissions::check_waiting(app, &[&DELETE_FILES]).err().unwrap_or_else(|| permission_refusal(&DELETE_FILES)),
        CommandOrigin::User | CommandOrigin::Rustide => "the file exists already, and nobody was asked whether to replace it".to_owned(),
    }
}

/// Checks that `document` is still open and that no other one is about the file at `path`.
///
/// # Errors
///
/// Returns which of the two is not so.
fn check_is_free(document: &DocumentEntry, path: &Path, app: &App) -> Result<(), String> {
    let well = main_document_well(app).ok_or("no documents can be open")?;
    let view = document.view().entity_id();
    if document_of(view, well.read(app)).is_none() {
        return Err("its document was closed".to_owned());
    }
    match well.read(app).find(path) {
        Some(other) if other.view().entity_id() != view => Err("the file is open in another tab".to_owned()),
        Some(_) | None => Ok(()),
    }
}

/// Returns the open document that `view` shows, whatever its path is by now.
pub(crate) fn document_of(view: EntityId, documents: &DocumentWell) -> Option<&DocumentEntry> {
    documents.documents().into_iter().find(|entry| entry.view().entity_id() == view)
}

/// Makes `document`, whose text after its first `written_count` edits is in the file at `path` now, the one of that file by calling `take`, and lets everything
/// that goes by the path of a document follow it. Before that the file joins the projects whose patterns take it, since it is on the disk whatever becomes of
/// the document.
///
/// # Errors
///
/// Returns why the document stays that of its old file: it was closed, or somebody opened the new file, while it was written.
fn move_document(document: &DocumentEntry, path: &Path, take: Box<dyn FnOnce(&mut App)>, written_count: usize, app: &mut App) -> Result<(), String> {
    if let Some(solution) = SolutionService::main(app) {
        solution.update(app, |service, context| service.add_items(&[path.to_path_buf()], &[], context));
    }
    check_is_free(document, path, app)?;
    let well = main_document_well(app).ok_or("no documents can be open")?;
    // Its file can have got another name while it was written.
    let document = &document.as_it_is_now(app);
    let old = document.path();
    if !is_same_path(old, path) {
        GlobalActions::note_saved_elsewhere(app, old);
    }
    take(app);
    // They stand at the statements of the text as it is now, so they move before anybody forgets what was changed in it.
    if let Some(breakpoints) = BreakpointService::main(app) {
        breakpoints.update(app, |service, context| service.move_to_file(old, path, context));
    }
    // The old file is as it was, so what is known to be in it is where the text of the disk has it.
    DocumentEdits::report_discarded(app, old);
    let edit_count = DocumentEdits::edit_count(app, path);
    DocumentEdits::report_saved(app, path, edit_count);
    DocumentEdits::move_text_of_agents(app, old, path, written_count);
    let renewed = document.renewed(app);
    well.update(app, |documents, context| documents.replace(renewed, context));
    Ok(())
}
