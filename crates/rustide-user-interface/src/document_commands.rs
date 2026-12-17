//! The commands that open, save, close and switch documents, and the `shell.documents` state.

use std::{path::PathBuf, rc::Rc};

use gpui::{App, Entity, PathPromptOptions};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};

use crate::{
    CommandDispatcher, CommandHandler, DocumentError, DocumentWell, StateRegistry, StatusMessage,
    document_editors::{editor_for, set_main_document_well},
};

/// File > Open > File... (Ctrl+O): opens a file in the editor registered for it.
pub const OPEN_FILE: CommandId = CommandId::new("file.open-file");
/// File > Save (Ctrl+S): saves the active document.
pub const SAVE: CommandId = CommandId::new("file.save");
/// File > Save All (Ctrl+Shift+S): saves every document with unsaved changes.
pub const SAVE_ALL: CommandId = CommandId::new("file.save-all");
/// Closes a document, the active one by default (Ctrl+F4).
pub const CLOSE_DOCUMENT: CommandId = CommandId::new("window.close-document");
/// Activates the open document at a path: a click on its tab.
pub const ACTIVATE_DOCUMENT: CommandId = CommandId::new("window.activate-document");
/// Activates the next document in tab order (Ctrl+F6).
pub const NEXT_DOCUMENT: CommandId = CommandId::new("window.next-document");
/// Activates the previous document in tab order (Ctrl+Shift+F6).
pub const PREVIOUS_DOCUMENT: CommandId = CommandId::new("window.previous-document");
/// Pins a document's tab, or unpins it, the active document's by default.
pub const PIN_TAB: CommandId = CommandId::new("window.pin-tab");

/// The input of File > Open > File...: without a path it asks for one with the platform's dialog.
const OPEN_FILE_PARAMETERS: &[CommandParameter] =
    &[CommandParameter { name: "path", description: "The absolute path of the file to open.", kind: ParameterKind::Path, is_required: false }];

/// The input of the commands that act on the active document unless told otherwise.
const OPTIONAL_DOCUMENT_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The path of an open document, as the state shell.documents lists it; the active document when left out.",
    kind: ParameterKind::Path,
    is_required: false,
}];

/// The input of the command that activates a document.
const DOCUMENT_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The path of an open document, as the state shell.documents lists it.",
    kind: ParameterKind::Path,
    is_required: true,
}];

/// Registers the document commands, whose handlers act on `documents`, and the `shell.documents` state.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands or the state is already registered.
pub(crate) fn register_document_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    set_main_document_well(app, documents);
    let open_documents = documents.clone();
    let open: CommandHandler = Rc::new(move |arguments, handler_app| {
        if let Some(path) = arguments.get("path") {
            return open_path(&open_documents, PathBuf::from(path), handler_app);
        }
        prompt_and_open(&open_documents, handler_app);
        Ok(())
    });
    CommandDispatcher::register(
        app,
        Command::new(OPEN_FILE, "File...").with_shortcut("Ctrl+O").with_icon("folder-open").with_parameters(OPEN_FILE_PARAMETERS),
        Some(open),
    )?;
    let save_documents = documents.clone();
    let save: CommandHandler = Rc::new(move |_, handler_app| {
        let active = save_documents.read(handler_app).active().cloned().ok_or_else(|| DocumentError::NoDocument.to_string())?;
        save_entries(&[active], handler_app);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SAVE, "Save").with_shortcut("Ctrl+S"), Some(save))?;
    let save_all_documents = documents.clone();
    let save_all: CommandHandler = Rc::new(move |_, handler_app| {
        let well = save_all_documents.read(handler_app);
        let dirty: Vec<_> = well.documents().into_iter().filter(|entry| entry.is_dirty(handler_app)).cloned().collect();
        save_entries(&dirty, handler_app);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SAVE_ALL, "Save All").with_shortcut("Ctrl+Shift+S"), Some(save_all))?;
    register_window_commands(app, documents)
}

/// Registers the commands that close, activate and pin documents, and the `shell.documents` state.
fn register_window_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let close_documents = documents.clone();
    let close: CommandHandler = Rc::new(move |arguments, handler_app| {
        let path = document_path(&close_documents, arguments, handler_app)?;
        close_documents.update(handler_app, |well, context| well.close(&path, context)).map_err(|error| error.to_string())
    });
    CommandDispatcher::register(
        app,
        Command::new(CLOSE_DOCUMENT, "Close Document").with_shortcut("Ctrl+F4").with_icon("close").with_parameters(OPTIONAL_DOCUMENT_PARAMETERS),
        Some(close),
    )?;
    let activate_documents = documents.clone();
    let activate: CommandHandler = Rc::new(move |arguments, handler_app| {
        let path = PathBuf::from(arguments.get("path").unwrap_or_default());
        activate_documents.update(handler_app, |well, context| well.activate(&path, context)).map_err(|error| error.to_string())
    });
    CommandDispatcher::register(app, Command::new(ACTIVATE_DOCUMENT, "Activate Document").with_parameters(DOCUMENT_PARAMETERS), Some(activate))?;
    for (id, label, shortcut, is_forward) in
        [(NEXT_DOCUMENT, "Next Document Window", "Ctrl+F6", true), (PREVIOUS_DOCUMENT, "Previous Document Window", "Ctrl+Shift+F6", false)]
    {
        let step_documents = documents.clone();
        let step: CommandHandler = Rc::new(move |_, handler_app| {
            step_documents.update(handler_app, |well, context| well.activate_neighbor(is_forward, context)).map_err(|error| error.to_string())
        });
        CommandDispatcher::register(app, Command::new(id, label).with_shortcut(shortcut), Some(step))?;
    }
    let pin_documents = documents.clone();
    let pin: CommandHandler = Rc::new(move |arguments, handler_app| {
        let path = document_path(&pin_documents, arguments, handler_app)?;
        pin_documents.update(handler_app, |well, context| well.toggle_pinned(&path, context)).map_err(|error| error.to_string())
    });
    CommandDispatcher::register(app, Command::new(PIN_TAB, "Pin Tab").with_icon("pin").with_parameters(OPTIONAL_DOCUMENT_PARAMETERS), Some(pin))?;
    let state_documents = documents.clone();
    StateRegistry::register(
        app,
        "shell.documents",
        "The open documents in tab order: each one's path, title, whether it has unsaved changes, is pinned or is active, and its editor's own state.",
        Rc::new(move |reader_app| state_documents.read(reader_app).to_json(reader_app)),
    )
    .map_err(|_| CommandError::DuplicateId { id: CommandId::new("shell.documents") })
}

/// Opens the file at `path` in the editor registered for it, or activates its tab when it is open already.
fn open_path(documents: &Entity<DocumentWell>, path: PathBuf, app: &mut App) -> Result<(), String> {
    if !path.is_absolute() {
        return Err(format!("{} is not an absolute path", path.display()));
    }
    if documents.read(app).find(&path).is_some() {
        return documents.update(app, |well, context| well.activate(&path, context)).map_err(|error| error.to_string());
    }
    let factory = editor_for(app, &path).ok_or_else(|| DocumentError::NoEditor { path: path.display().to_string() }.to_string())?;
    let entry = (factory.open)(path, app);
    documents.update(app, |well, context| well.open(entry, context));
    Ok(())
}

/// Asks for a file with the platform's open dialog and opens the one chosen.
fn prompt_and_open(documents: &Entity<DocumentWell>, app: &mut App) {
    let receiver = app.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Open".into()) });
    let chosen_documents = documents.clone();
    app.spawn(async move |task_app| {
        let path = match receiver.await {
            Ok(Ok(Some(mut paths))) => paths.pop(),
            Ok(Ok(None)) | Err(_) => None,
            Ok(Err(error)) => {
                tracing::warn!(%error, "the open dialog failed");
                None
            }
        };
        if let Some(path) = path {
            task_app.update(|open_app| {
                if let Err(message) = open_path(&chosen_documents, path, open_app) {
                    StatusMessage::set(open_app, message);
                }
            });
        }
    })
    .detach();
}

/// Starts saving `entries`, and shows in the status bar when they are saved or why one could not be.
fn save_entries(entries: &[crate::DocumentEntry], app: &mut App) {
    let tasks: Vec<_> = entries.iter().map(|entry| (entry.path().display().to_string(), entry.save(app))).collect();
    app.spawn(async move |task_app| {
        let mut failures = Vec::new();
        for (path, task) in tasks {
            if let Err(error) = task.await {
                failures.push(format!("{path} could not be saved: {error}"));
            }
        }
        task_app.update(|status_app| {
            let message = if failures.is_empty() { "Item(s) Saved".to_owned() } else { failures.join("; ") };
            StatusMessage::set(status_app, message);
        });
    })
    .detach();
}

/// Returns the path the `path` argument names, or the active document's when it is left out.
fn document_path(documents: &Entity<DocumentWell>, arguments: &CommandArguments, app: &App) -> Result<PathBuf, String> {
    match arguments.get("path") {
        Some(path) => Ok(PathBuf::from(path)),
        None => documents.read(app).active().map(|entry| entry.path().to_path_buf()).ok_or_else(|| DocumentError::NoDocument.to_string()),
    }
}
