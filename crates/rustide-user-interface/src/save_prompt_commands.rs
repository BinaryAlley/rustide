//! The save prompt's command and its `shell.save-prompt` state, and the closing and quitting that ask it first
//! (EDITOR-081, EDITOR-121).

use std::{path::Path, rc::Rc};

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, Command, CommandError, CommandId, CommandParameter, ParameterKind, PermissionNeed};
use serde_json::Value;

use crate::{
    CommandDispatcher, CommandHandler, DISCARD_UNSAVED_WORK, DocumentEntry, DocumentError, DocumentWell, StateRegistry, StatusMessage,
    document_commands::{SAVED_MESSAGE, save_failure_message},
    save_prompt::{SavePrompt, SavePromptAnswer, SavePromptPurpose},
};

/// Answers the save prompt: one of its buttons, Enter, Esc or its title bar's close button (EDITOR-121).
pub const ANSWER_SAVE_PROMPT: CommandId = CommandId::new("window.answer-save-prompt");

/// The input of the command that answers the save prompt.
const ANSWER_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "answer",
    description: "save saves the listed documents and goes on, dont-save goes on without saving, cancel keeps them open.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// What agents need for the answer that throws unsaved changes away.
const ANSWER_ACCESS: AgentAccess =
    AgentAccess::NeedsPermissions(&[PermissionNeed::ForArgument { permission: &DISCARD_UNSAVED_WORK, parameter: "answer", values: &["dont-save"] }]);

/// Registers the command that answers the save prompt of `documents`, and the `shell.save-prompt` state.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the command or the state is already registered.
pub(crate) fn register_save_prompt_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let answer_documents = documents.clone();
    let answer: CommandHandler = Rc::new(move |arguments, handler_app| {
        let answer = SavePromptAnswer::from_name(arguments.get("answer").unwrap_or_default()).map_err(|error| error.to_string())?;
        answer_save_prompt(&answer_documents, answer, handler_app).map_err(|error| error.to_string())
    });
    let command = Command::new(ANSWER_SAVE_PROMPT, "Answer Save Prompt").with_parameters(ANSWER_PARAMETERS).with_agent_access(ANSWER_ACCESS);
    CommandDispatcher::register(app, command, Some(answer))?;
    let state_documents = documents.clone();
    StateRegistry::register(
        app,
        "shell.save-prompt",
        "The save prompt: null while it is closed; otherwise the documents with unsaved changes it lists, each with its path and label, and the answer Enter gives.",
        Rc::new(move |reader_app| {
            let well = state_documents.read(reader_app);
            well.save_prompt().map_or(Value::Null, |prompt| prompt.to_json(well, reader_app))
        }),
    )
    .map_err(|_| CommandError::DuplicateId { id: CommandId::new("shell.save-prompt") })
}

/// Closes the document at `path` when it has no unsaved changes; otherwise opens the save prompt listing it.
///
/// # Errors
///
/// Returns why nothing happened: the save prompt is open already, or no document has this path.
pub(crate) fn close_or_prompt(documents: &Entity<DocumentWell>, path: &Path, app: &mut App) -> Result<(), String> {
    let current = documents.read(app);
    if current.save_prompt().is_some() {
        return Err(DocumentError::SavePromptOpen.to_string());
    }
    let is_dirty = current.find(path).ok_or_else(|| DocumentError::NotOpen { path: path.display().to_string() }.to_string())?.is_dirty(app);
    if is_dirty {
        let prompt = SavePrompt::new(vec![path.to_path_buf()], SavePromptPurpose::CloseDocuments);
        return documents.update(app, |well, context| well.open_save_prompt(prompt, context)).map_err(|error| error.to_string());
    }
    documents.update(app, |well, context| well.close(path, context)).map_err(|error| error.to_string())
}

/// Quits Rustide when no document has unsaved changes; otherwise opens the save prompt listing every document that
/// has, in tab order. File > Exit and closing the main window both come here.
///
/// # Errors
///
/// Returns why nothing happened: the save prompt is open already.
pub(crate) fn exit_or_prompt(documents: &Entity<DocumentWell>, app: &mut App) -> Result<(), String> {
    let current = documents.read(app);
    if current.save_prompt().is_some() {
        return Err(DocumentError::SavePromptOpen.to_string());
    }
    let changed: Vec<_> = current.documents().into_iter().filter(|entry| entry.is_dirty(app)).map(|entry| entry.path().to_path_buf()).collect();
    if changed.is_empty() {
        app.quit();
        return Ok(());
    }
    let prompt = SavePrompt::new(changed, SavePromptPurpose::Exit);
    documents.update(app, |well, context| well.open_save_prompt(prompt, context)).map_err(|error| error.to_string())
}

/// Closes the save prompt of `documents` and acts on `answer`: Save saves the listed documents one after another and
/// goes on, Don't Save goes on at once, Cancel does nothing more. Going on closes the listed documents, or quits.
///
/// # Errors
///
/// Returns [`DocumentError::NoSavePrompt`] when no save prompt is open.
fn answer_save_prompt(documents: &Entity<DocumentWell>, answer: SavePromptAnswer, app: &mut App) -> Result<(), DocumentError> {
    let prompt = documents.update(app, DocumentWell::take_save_prompt)?;
    match answer {
        SavePromptAnswer::Save => save_and_go_on(documents, &prompt, app),
        SavePromptAnswer::DontSave => go_on(documents, &prompt, app),
        SavePromptAnswer::Cancel => {}
    }
    Ok(())
}

/// Closes the documents `prompt` lists, or quits when it was asked on the way out.
fn go_on(documents: &Entity<DocumentWell>, prompt: &SavePrompt, app: &mut App) {
    match prompt.purpose() {
        SavePromptPurpose::CloseDocuments => {
            for path in prompt.paths() {
                close_listed(documents, path, app);
            }
        }
        SavePromptPurpose::Exit => app.quit(),
    }
}

/// Saves the documents `prompt` lists one after another, closing each once it is saved, then quits when the prompt
/// was asked on the way out. When a save fails, that document and the ones after it stay open and changed, Rustide
/// does not quit, and the status bar says why.
fn save_and_go_on(documents: &Entity<DocumentWell>, prompt: &SavePrompt, app: &mut App) {
    let well = documents.read(app);
    let entries: Vec<DocumentEntry> = prompt.paths().iter().filter_map(|path| well.find(path).cloned()).collect();
    let purpose = prompt.purpose();
    let saved_documents = documents.clone();
    app.spawn(async move |task_app| {
        for entry in entries {
            let saving = task_app.update(|save_app| entry.save(save_app));
            if let Err(error) = saving.await {
                task_app.update(|status_app| StatusMessage::set(status_app, save_failure_message(entry.path(), &error)));
                return;
            }
            task_app.update(|close_app| close_listed(&saved_documents, entry.path(), close_app));
        }
        task_app.update(|done_app| match purpose {
            SavePromptPurpose::CloseDocuments => StatusMessage::set(done_app, SAVED_MESSAGE),
            SavePromptPurpose::Exit => done_app.quit(),
        });
    })
    .detach();
}

/// Closes the listed document at `path`; one that closed some other way meanwhile is passed over.
fn close_listed(documents: &Entity<DocumentWell>, path: &Path, app: &mut App) {
    if let Err(error) = documents.update(app, |well, context| well.close(path, context)) {
        tracing::debug!(%error, "a document the save prompt listed was closed already");
    }
}
